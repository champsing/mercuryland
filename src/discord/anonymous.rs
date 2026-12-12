use crate::anonymous as escrow;
use crate::audit::{self, Actor, AuditRecord, Category};
use crate::config::CONFIG;
use crate::database;
use crate::database::anonymous as anonymous_db;
use crate::database::anonymous::AnonymousMessage;
use crate::error::ServerError;
use chrono::Utc;
use poise;
use serenity::all::*;

const BUTTON_ID: &str = "anonymous_button";
const MODAL_ID: &str = "anonymous_modal";

#[poise::command(slash_command, guild_only)]
pub async fn anonymous(_ctx: super::Context<'_>) -> Result<(), ServerError> {
    Ok(())
}

#[poise::command(slash_command, guild_only)]
pub async fn create(ctx: super::Context<'_>) -> Result<(), ServerError> {
    if !CONFIG.discord.admin.contains(&ctx.author().id.get()) {
        ctx.send(
            poise::CreateReply::default()
                .content("您沒有權限")
                .ephemeral(true),
        )
        .await?;
        return Ok(());
    }

    if let Err(err) = escrow::envelope_channel_id().await {
        ctx.send(
            poise::CreateReply::default()
                .content(format!("請先在系統設定頁設定匿名信封頻道（{err}）"))
                .ephemeral(true),
        )
        .await?;
        return Ok(());
    }
    if let Err(err) = escrow::guardian_pubkey() {
        ctx.send(
            poise::CreateReply::default()
                .content(format!("匿名 guardian 公鑰尚未設定（{err}）"))
                .ephemeral(true),
        )
        .await?;
        return Ok(());
    }

    let button = CreateButton::new(BUTTON_ID)
        .label("匿名發言")
        .style(ButtonStyle::Primary);
    let message = CreateMessage::new()
        .content("點擊按鈕進行匿名發言")
        .components(vec![CreateActionRow::Buttons(vec![button])])
        .allowed_mentions(CreateAllowedMentions::default());

    ctx.channel_id().send_message(&ctx.http(), message).await?;

    ctx.send(
        poise::CreateReply::default()
            .content("匿名發言按鈕已設定")
            .ephemeral(true),
    )
    .await?;
    Ok(())
}

/// Poise dispatches gateway events here after command handling.
pub async fn handle_event(ctx: &Context, event: &FullEvent) -> Result<(), ServerError> {
    if let FullEvent::InteractionCreate { interaction } = event {
        match interaction {
            Interaction::Component(component) if component.data.custom_id == BUTTON_ID => {
                handle_component(ctx, component).await?;
            }
            Interaction::Modal(modal) if modal.data.custom_id == MODAL_ID => {
                handle_modal(ctx, modal).await?;
            }
            _ => {}
        }
    }
    Ok(())
}

async fn handle_component(
    ctx: &Context,
    component: &ComponentInteraction,
) -> Result<(), ServerError> {
    let modal = CreateModal::new(MODAL_ID, "匿名發言").components(vec![
        CreateActionRow::InputText(
            CreateInputText::new(InputTextStyle::Paragraph, "內容", "content").max_length(2000),
        ),
        CreateActionRow::InputText(
            CreateInputText::new(InputTextStyle::Short, "圖片 URL (可選)", "image_url")
                .required(false),
        ),
    ]);

    component
        .create_response(&ctx.http, CreateInteractionResponse::Modal(modal))
        .await?;
    Ok(())
}

async fn handle_modal(ctx: &Context, modal: &ModalInteraction) -> Result<(), ServerError> {
    // Acknowledge within Discord's 3-second window before any DB/HTTP work.
    modal.defer_ephemeral(&ctx.http).await?;

    let content = input_value(modal, 0).trim().to_string();
    if content.is_empty() {
        return modal_error(ctx, modal, "內容不能為空。").await;
    }
    if content.chars().count() > 2000 {
        return modal_error(ctx, modal, "內容不可超過 2000 字。").await;
    }

    let image_url = match input_value(modal, 1).trim().to_string() {
        value if value.is_empty() => None,
        value if value.starts_with("http://") || value.starts_with("https://") => Some(value),
        _ => return modal_error(ctx, modal, "圖片 URL 必須以 http:// 或 https:// 開頭。").await,
    };

    let Some(guild_id) = modal.guild_id else {
        return modal_error(ctx, modal, "匿名發言只能在伺服器頻道使用。").await;
    };

    if let Err(err) = escrow::envelope_channel_id().await {
        return modal_error(ctx, modal, format!("匿名信封頻道尚未設定（{err}）。")).await;
    }
    if let Err(err) = escrow::guardian_pubkey() {
        return modal_error(ctx, modal, format!("匿名 guardian 公鑰尚未設定（{err}）。")).await;
    }

    let uid = modal.user.id.get();
    let handle = modal.user.name.clone();
    let display_name = modal
        .user
        .global_name
        .clone()
        .unwrap_or_else(|| handle.clone());
    let hash = match escrow::hash_author(uid) {
        Ok(hash) => hash,
        Err(err) => return modal_error(ctx, modal, format!("無法建立匿名訊息（{err}）。")).await,
    };

    let mut message = AnonymousMessage {
        id: 0,
        author_hash: hash,
        content: content.clone(),
        image_url: image_url.clone(),
        guild_id: guild_id.get() as i64,
        public_channel_id: modal.channel_id.get() as i64,
        public_message_id: None,
        created_at: Utc::now(),
        guardian_ciphertext: None,
        guardian_status: "pending".to_string(),
        guardian_envelope_id: None,
        guardian_sent_at: None,
        guardian_attempt_at: None,
    };

    // Insert and encrypt in one transaction: a committed row always carries
    // the guardian ciphertext, so a crash cannot strand the UID in memory.
    let stored =
        tokio::task::spawn_blocking(move || -> Result<(i64, AnonymousMessage), ServerError> {
            let mut connection = database::get_connection()?;
            let transaction = connection.transaction()?;
            let id = anonymous_db::insert_pending(&transaction, &message)?;
            let ciphertext = escrow::encrypt_uid(uid, id, &handle, &display_name)?;
            anonymous_db::set_ciphertext(&transaction, id, &ciphertext)?;
            transaction.commit()?;
            message.id = id;
            message.guardian_ciphertext = Some(ciphertext);
            Ok((id, message))
        })
        .await
        .map_err(|err| ServerError::Internal(format!("anonymous insert join error: {err}")))?;

    let (id, mut message) = match stored {
        Ok(value) => value,
        Err(err) => {
            log::error!("anonymous insert failed: {err}");
            return modal_error(ctx, modal, "資料庫錯誤，請稍後再試。").await;
        }
    };

    let color = Color::from_rgb(
        rand::random::<u8>(),
        rand::random::<u8>(),
        rand::random::<u8>(),
    );
    let public_embed = anonymous_embed(id, &content, image_url.as_deref(), color);

    let public_message = ChannelId::new(modal.channel_id.get())
        .send_message(
            &ctx.http,
            CreateMessage::new()
                .embed(public_embed)
                .allowed_mentions(CreateAllowedMentions::default()),
        )
        .await;

    let public_message = match public_message {
        Ok(message) => message,
        Err(err) => {
            log::error!("anonymous public post failed: {err}");
            delete_message(id).await;
            return modal_error(ctx, modal, "匿名訊息發送失敗，請稍後再試。").await;
        }
    };

    let public_message_id = public_message.id.get() as i64;
    let update = tokio::task::spawn_blocking(move || -> Result<(), ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        anonymous_db::set_public_message_id(&transaction, id, public_message_id)?;
        transaction.commit()?;
        Ok(())
    })
    .await;
    match update {
        Ok(Ok(())) => {}
        Ok(Err(err)) => {
            log::error!("anonymous public message ID update failed: {err}");
            return modal_error(ctx, modal, "匿名訊息已發送，但紀錄更新失敗。").await;
        }
        Err(err) => {
            log::error!("anonymous public-id join error: {err}");
            return modal_error(ctx, modal, "匿名訊息已發送，但紀錄更新失敗。").await;
        }
    }
    message.public_message_id = Some(public_message_id);

    // The envelope retry loop will pick this up if this attempt fails.
    if let Err(err) = escrow::dispatch(&ctx.http, id).await {
        log::error!("anonymous envelope dispatch failed for #{id}: {err}");
    }

    audit::record(
        AuditRecord::new(
            Category::Anonymous,
            Actor::system("anonymous"),
            "anonymous.message.create",
        )
        .target("anonymous_message", id)
        .after_json(serde_json::json!({
            "id": id,
            "author_hash": message.author_hash,
            "content": message.content,
            "public_channel_id": message.public_channel_id,
            "public_message_id": public_message_id,
        }))
        .source("discord:/anonymous"),
    );

    let _ = modal
        .edit_response(
            &ctx.http,
            EditInteractionResponse::new().content("發送成功"),
        )
        .await;
    Ok(())
}

fn input_value(modal: &ModalInteraction, row: usize) -> String {
    modal
        .data
        .components
        .get(row)
        .and_then(|row| row.components.first())
        .and_then(|component| match component {
            ActionRowComponent::InputText(input) => input.value.clone(),
            _ => None,
        })
        .unwrap_or_default()
}

fn anonymous_embed(id: i64, content: &str, image_url: Option<&str>, color: Color) -> CreateEmbed {
    let mut embed = CreateEmbed::new()
        .title(format!("匿名水星 #{id}"))
        .description(content)
        .color(color);
    if let Some(url) = image_url {
        embed = embed.image(url);
    }
    embed
}

async fn delete_message(id: i64) {
    let _ = tokio::task::spawn_blocking(move || -> Result<(), ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        anonymous_db::delete_message(&transaction, id)?;
        transaction.commit()?;
        Ok(())
    })
    .await;
}

async fn modal_error(
    ctx: &Context,
    modal: &ModalInteraction,
    message: impl Into<String>,
) -> Result<(), ServerError> {
    let _ = modal
        .edit_response(&ctx.http, EditInteractionResponse::new().content(message))
        .await;
    Ok(())
}
