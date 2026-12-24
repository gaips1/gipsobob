use crate::types::*;
use std::fmt::Write;

/// Топ 10 гаремов по количеству пользователей
#[poise::command(
    slash_command,
    rename = "таблица-лидеров",
    ephemeral,
    install_context = "User | Guild",
    interaction_context = "Guild | BotDm | PrivateChannel"
)]
pub async fn harems(ctx: Context<'_>) -> Result<(), Error> {
    let pool = &ctx.data().pool;

    let harems: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT h.author_id, COUNT(u.id) AS members \
        FROM harems h \
        INNER JOIN users u ON u.harem_id = h.id \
        GROUP BY h.author_id \
        ORDER BY members DESC \
        LIMIT 10;",
    )
    .fetch_all(pool)
    .await?;

    if harems.len() == 0 {
        ctx.say("К сожалению, гаремов пока нет.").await?;
        return Ok(());
    }

    let mut text = String::new();
    for (i, &h) in harems.iter().enumerate() {
        let _ = write!(text, "**{}.** <@{}> - {} пользователей\n", i + 1, h.0, h.1);
    }

    let embed = serenity::CreateEmbed::default()
        .title("Топ 10 гаремов по количеству пользователей (включая создателя)")
        .description(text)
        .colour(serenity::colours::branding::BLURPLE);

    ctx.send(poise::CreateReply::default().embed(embed).ephemeral(true))
        .await?;

    Ok(())
}
