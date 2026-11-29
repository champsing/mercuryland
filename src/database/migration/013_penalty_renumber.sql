-- Renumber penalty ids to a gap-free 1..N sequence.
-- The table is rebuilt because primary keys cannot be rewritten safely in place.
CREATE TABLE `penalty_renumbered` (
    `id` INTEGER PRIMARY KEY NOT NULL,
    `date` DATE NOT NULL,
    `name` TEXT NOT NULL,
    `detail` TEXT NOT NULL,
    `state` INTEGER NOT NULL,
    `history` TEXT NOT NULL
);

INSERT INTO `penalty_renumbered` (`id`, `date`, `name`, `detail`, `state`, `history`)
SELECT ROW_NUMBER() OVER (ORDER BY `id`), `date`, `name`, `detail`, `state`, `history`
FROM `penalty`;

DROP TABLE `penalty`;
ALTER TABLE `penalty_renumbered` RENAME TO `penalty`;
