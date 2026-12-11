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

    if let Err(err) = escrow::record_channel_id().await {
        ctx.send(
            poise::CreateReply::default()
                .content(format!("請先在系統設定頁設定匿名記錄頻道（{err}）"))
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

/// Poise dispatches every gateway event here after command handling.
pub async fn handle_event(ctx: &Context, event: &FullEvent) -> Result<(), ServerError> {
    match event {
        FullEvent::InteractionCreate { interaction } => {
            handle_interaction(ctx, interaction).await?;
        }
        FullEvent::ReactionAdd { add_reaction } => {
            handle_reaction(ctx, add_reaction).await?;
        }
        _ => {}
    }
    Ok(())
}

async fn handle_interaction(ctx: &Context, interaction: &Interaction) -> Result<(), ServerError> {
    match interaction {
        Interaction::Component(component) if component.data.custom_id == BUTTON_ID => {
            handle_component(ctx, component).await?;
        }
        Interaction::Modal(modal) if modal.data.custom_id == MODAL_ID => {
            handle_modal(ctx, modal).await?;
        }
        _ => {}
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

    let record_channel = match escrow::record_channel_id().await {
        Ok(channel) => channel,
        Err(err) => {
            return modal_error(ctx, modal, format!("匿名記錄頻道尚未設定（{err}）。")).await;
        }
    };

    let uid = modal.user.id.get();
    let handle = modal.user.name.clone();
    let display_name = modal
        .user
        .global_name
        .clone()
        .unwrap_or_else(|| handle.clone());

    let hash = match escrow::escrow(uid, handle, display_name) {
        Ok(hash) => hash,
        Err(err) => return modal_error(ctx, modal, format!("無法建立匿名訊息（{err}）。")).await,
    };
    let session_id = match escrow::session_id() {
        Ok(session) => session.to_string(),
        Err(err) => {
            escrow::forget(&hash);
            return modal_error(ctx, modal, format!("無法建立匿名訊息（{err}）。")).await;
        }
    };

    let message = escrow::new_message(
        &session_id,
        hash.clone(),
        content.clone(),
        image_url.clone(),
        guild_id.get() as i64,
        modal.channel_id.get() as i64,
        record_channel as i64,
    );

    let stored =
        tokio::task::spawn_blocking(move || -> Result<(i64, AnonymousMessage), ServerError> {
            let mut connection = database::get_connection()?;
            let transaction = connection.transaction()?;
            anonymous_db::ensure_session(&transaction, &message.session_id, message.created_at)?;
            let id = anonymous_db::insert_message(&transaction, &message)?;
            transaction.commit()?;
            let mut message = message;
            message.id = id;
            Ok((id, message))
        })
        .await
        .map_err(|err| ServerError::Internal(format!("anonymous insert join error: {err}")))?;

    let (id, mut message) = match stored {
        Ok(value) => value,
        Err(err) => {
            log::error!("anonymous insert failed: {err}");
            escrow::forget(&hash);
            return modal_error(ctx, modal, "資料庫錯誤，請稍後再試。").await;
        }
    };

    let color = Color::from_rgb(
        rand::random::<u8>(),
        rand::random::<u8>(),
        rand::random::<u8>(),
    );
    let public_embed = public_embed(id, &content, image_url.as_deref(), color);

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
            escrow::forget(&hash);
            return modal_error(ctx, modal, "匿名訊息發送失敗，請稍後再試。").await;
        }
    };

    let public_message_id = public_message.id.get() as i64;
    message.public_message_id = Some(public_message_id);

    let record_message = ChannelId::new(record_channel)
        .send_message(
            &ctx.http,
            CreateMessage::new()
                .embed(record_log_embed(&message))
                .allowed_mentions(CreateAllowedMentions::default()),
        )
        .await;
    let record_message_id = match record_message {
        Ok(message) => Some(message.id.get() as i64),
        Err(err) => {
            log::error!("anonymous record log failed: {err}");
            None
        }
    };
    message.record_message_id = record_message_id;

    if let Err(err) = store_message_ids(id, public_message_id, record_message_id).await {
        log::error!("anonymous message ID update failed: {err}");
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
            "session_id": message.session_id,
            "author_hash": message.author_hash,
            "content": message.content,
            "public_channel_id": message.public_channel_id,
            "public_message_id": public_message_id,
            "record_channel_id": record_channel,
            "record_message_id": record_message_id,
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

async fn handle_reaction(ctx: &Context, reaction: &Reaction) -> Result<(), ServerError> {
    let Some(revealer) = CONFIG.discord.anonymous_revealer else {
        return Ok(());
    };
    let Some(user_id) = reaction.user_id else {
        return Ok(());
    };
    if !is_reveal_reaction(&reaction.emoji, user_id.get(), revealer) {
        return Ok(());
    }
    let Some(guild_id) = reaction.guild_id else {
        return Ok(());
    };

    let public_message_id = reaction.message_id.get() as i64;
    let row = match lookup_message(public_message_id).await {
        Ok(row) => row,
        Err(err) => {
            log::error!("anonymous reaction lookup failed: {err}");
            return Ok(());
        }
    };
    let Some(row) = row else {
        return Ok(());
    };
    if row.revealed_at.is_some() {
        return Ok(());
    }

    let author = match escrow::resolve_author(&ctx.http, &row.author_hash, &row.session_id).await {
        Ok(author) => author,
        Err(err) => {
            log::error!("anonymous author resolve failed for #{}: {err}", row.id);
            if let Ok(channel) = reveal_channel(&row).await {
                let _ = ChannelId::new(channel)
                    .send_message(
                        &ctx.http,
                        CreateMessage::new()
                            .content(format!("⚠️ 無法揭露匿名水星 #{}：{err}", row.id))
                            .allowed_mentions(CreateAllowedMentions::default()),
                    )
                    .await;
            }
            return Ok(());
        }
    };

    let (display_name, handle, avatar) = profile(ctx, guild_id, author.uid, &author).await;

    if !claim_reveal(row.id, revealer).await? {
        return Ok(());
    }

    let channel = match reveal_channel(&row).await {
        Ok(channel) => channel,
        Err(err) => {
            unmark_reveal(row.id).await;
            return Err(err);
        }
    };

    let mut message = CreateMessage::new()
        .embed(reveal_embed(
            &row,
            &author,
            &display_name,
            &handle,
            avatar.as_deref(),
            revealer,
        ))
        .allowed_mentions(CreateAllowedMentions::default());
    if let Some(record_message_id) = row.record_message_id {
        message = message.reference_message((
            ChannelId::new(channel),
            MessageId::new(record_message_id as u64),
        ));
    }

    match ChannelId::new(channel)
        .send_message(&ctx.http, message)
        .await
    {
        Ok(sent) => {
            audit::record(
                AuditRecord::new(
                    Category::Anonymous,
                    Actor::discord(revealer),
                    "anonymous.message.reveal",
                )
                .target("anonymous_message", row.id)
                .extra(serde_json::json!({
                    "author_hash": row.author_hash,
                    "public_message_id": public_message_id,
                    "reveal_message_id": sent.id.get(),
                    "record_channel_id": channel,
                }))
                .source("discord:/anonymous/reveal"),
            );
            Ok(())
        }
        Err(err) => {
            unmark_reveal(row.id).await;
            log::error!("anonymous reveal post failed for #{}: {err}", row.id);
            Err(err.into())
        }
    }
}

fn is_reveal_reaction(emoji: &ReactionType, user_id: u64, revealer: u64) -> bool {
    user_id == revealer && matches!(emoji, ReactionType::Unicode(value) if value == "💀")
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

fn public_embed(id: i64, content: &str, image_url: Option<&str>, color: Color) -> CreateEmbed {
    let mut embed = CreateEmbed::new()
        .title(format!("匿名水星 #{id}"))
        .description(content)
        .color(color);
    if let Some(url) = image_url {
        embed = embed.image(url);
    }
    embed
}

fn record_log_embed(message: &AnonymousMessage) -> CreateEmbed {
    let mut embed = CreateEmbed::new()
        .title(format!("匿名水星 #{} — 紀錄", message.id))
        .description(&message.content)
        .color(0x5865f2)
        .field("作者雜湊", format!("`{}`", message.author_hash), false)
        .field(
            "訊息時間",
            format!("<t:{}:f>", message.created_at.timestamp()),
            true,
        );
    if let Some(url) = &message.image_url {
        embed = embed.image(url);
    }
    if let Some(public_message_id) = message.public_message_id {
        embed = embed.field(
            "原始訊息",
            format!(
                "https://discord.com/channels/{}/{}/{}",
                message.guild_id, message.public_channel_id, public_message_id
            ),
            false,
        );
    }
    embed
}

fn reveal_embed(
    message: &AnonymousMessage,
    author: &escrow::EscrowedAuthor,
    display_name: &str,
    handle: &str,
    avatar: Option<&str>,
    revealer: u64,
) -> CreateEmbed {
    let mut embed = CreateEmbed::new()
        .title(format!("匿名水星 #{} — 作者揭露", message.id))
        .description(&message.content)
        .color(0xed4245)
        .field(
            "作者",
            format_author(display_name, handle, author.uid),
            false,
        )
        .field("揭露者", format!("<@{revealer}>"), true)
        .field(
            "訊息時間",
            format!("<t:{}:f>", message.created_at.timestamp()),
            true,
        )
        .field("作者雜湊", format!("`{}`", message.author_hash), false);
    if let Some(public_message_id) = message.public_message_id {
        embed = embed.field(
            "原始訊息",
            format!(
                "https://discord.com/channels/{}/{}/{}",
                message.guild_id, message.public_channel_id, public_message_id
            ),
            false,
        );
    }
    if let Some(url) = &message.image_url {
        embed = embed.image(url);
    }
    if let Some(url) = avatar {
        embed = embed.thumbnail(url);
    }
    embed
}

fn format_author(display_name: &str, handle: &str, uid: u64) -> String {
    format!("**{display_name}**\n@{handle} · UID `{uid}`")
}

async fn profile(
    ctx: &Context,
    guild_id: GuildId,
    uid: u64,
    fallback: &escrow::EscrowedAuthor,
) -> (String, String, Option<String>) {
    let user_id = UserId::new(uid);
    if let Ok(member) = ctx.http.get_member(guild_id, user_id).await {
        let avatar = member
            .avatar_url()
            .or_else(|| member.user.avatar_url())
            .or_else(|| Some(member.user.default_avatar_url()));
        return (
            member.display_name().to_string(),
            member.user.name.clone(),
            avatar,
        );
    }
    if let Ok(user) = ctx.http.get_user(user_id).await {
        let display_name = user
            .global_name
            .clone()
            .unwrap_or_else(|| user.name.clone());
        let avatar = user
            .avatar_url()
            .or_else(|| Some(user.default_avatar_url()));
        return (display_name, user.name.clone(), avatar);
    }
    (fallback.display_name.clone(), fallback.handle.clone(), None)
}

async fn lookup_message(public_message_id: i64) -> Result<Option<AnonymousMessage>, ServerError> {
    tokio::task::spawn_blocking(move || -> Result<Option<AnonymousMessage>, ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        let row = anonymous_db::by_public_message_id(&transaction, public_message_id)?;
        transaction.commit()?;
        Ok(row)
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous lookup join error: {err}")))?
}

async fn store_message_ids(
    id: i64,
    public_message_id: i64,
    record_message_id: Option<i64>,
) -> Result<(), ServerError> {
    tokio::task::spawn_blocking(move || -> Result<(), ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        anonymous_db::set_message_ids(&transaction, id, public_message_id, record_message_id)?;
        transaction.commit()?;
        Ok(())
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous update join error: {err}")))?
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

async fn claim_reveal(id: i64, revealer: u64) -> Result<bool, ServerError> {
    tokio::task::spawn_blocking(move || -> Result<bool, ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        let claimed = anonymous_db::mark_revealed(&transaction, id, revealer as i64, Utc::now())?;
        transaction.commit()?;
        Ok(claimed)
    })
    .await
    .map_err(|err| ServerError::Internal(format!("anonymous reveal claim join error: {err}")))?
}

async fn unmark_reveal(id: i64) {
    let _ = tokio::task::spawn_blocking(move || -> Result<(), ServerError> {
        let mut connection = database::get_connection()?;
        let transaction = connection.transaction()?;
        anonymous_db::unmark_revealed(&transaction, id)?;
        transaction.commit()?;
        Ok(())
    })
    .await;
}

async fn reveal_channel(message: &AnonymousMessage) -> Result<u64, ServerError> {
    match message.record_channel_id {
        Some(channel) => Ok(channel as u64),
        None => escrow::record_channel_id().await,
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_revealer_skull_triggers() {
        let skull = ReactionType::Unicode("💀".to_string());
        let other = ReactionType::Unicode("👎".to_string());
        assert!(is_reveal_reaction(&skull, 7, 7));
        assert!(!is_reveal_reaction(&skull, 8, 7));
        assert!(!is_reveal_reaction(&other, 7, 7));
    }

    #[test]
    fn author_renders_name_handle_and_uid() {
        assert_eq!(
            format_author("惡靈", "oreki", 123456789),
            "**惡靈**\n@oreki · UID `123456789`"
        );
    }
}
