use poise::serenity_prelude::utils::CreateQuickModal;
use pretty_decimal::PrettyDecimal;
use rust_decimal::Decimal;
use rust_decimal::prelude::ToPrimitive as _;

use crate::checks::sbp_check;
use crate::modules::sbp::USER_UNAUTHORIZED_ERROR;
use crate::types::*;

async fn transfer(
    ctx: Context<'_>,
    user: serenity::User,
    amount: f64,
    comment: Option<String>,
) -> Result<(), Error> {
    let pool = &ctx.data().pool;

    let amount = match Decimal::try_from(amount) {
        Ok(d) => d.round_dp(2),
        Err(_) => {
            ctx.say("Указана некорректная сумма").await?;
            return Ok(());
        }
    };

    if user.bot {
        ctx.say("Нельзя переводить бебры боту, баранище!!!!!!!!!!!!!")
            .await?;
        return Ok(());
    }

    if amount.is_zero() || amount.is_sign_negative() {
        ctx.say("Пожалуйста, введите положительное или не нулевое число бебр")
            .await?;
        return Ok(());
    }

    if user.id == ctx.author().id {
        ctx.say("Нельзя переводить бебры самому себе").await?;
        return Ok(());
    }

    if comment.as_ref().is_some_and(|c| c.chars().count() > 50) {
        ctx.say("Длина комментария к переводу не может превышать 50 символов")
            .await?;
        return Ok(());
    }

    let mut tx = pool.begin().await?;

    let author_id: i64 = ctx.author().id.into();
    let user_id: i64 = user.id.into();

    let rows: Vec<(i64, Decimal, bool)> = sqlx::query_as(
        "SELECT id, balance, notifications FROM sbp_users WHERE id IN ($1, $2) ORDER BY id FOR UPDATE",
    )
    .bind(author_id)
    .bind(user_id)
    .fetch_all(&mut *tx)
    .await?;

    let author_balance = rows
        .iter()
        .find(|r| r.0 == author_id)
        .map(|r| r.1)
        .unwrap();

    if author_balance < amount {
        tx.rollback().await?;
        ctx.say("У вас не хватает бебр").await?;
        return Ok(());
    }

    let Some(user_sbp) = rows.iter().find(|r| r.0 == user_id).map(|r| (r.1, r.2)) else {
        tx.rollback().await?;
        ctx.say(USER_UNAUTHORIZED_ERROR).await?;
        return Ok(());
    };

    sqlx::query("UPDATE sbp_users SET balance = balance - $1 WHERE id = $2")
        .bind(amount)
        .bind(author_id)
        .execute(&mut *tx)
        .await?;

    sqlx::query("UPDATE sbp_users SET balance = balance + $1 WHERE id = $2")
        .bind(amount)
        .bind(user_id)
        .execute(&mut *tx)
        .await?;

    tx.commit().await?;

    let _ = add_user_quest_progress(
        pool,
        ctx.serenity_context(),
        ctx.author().id.get(),
        "transfer",
        Some(user.id.get()),
        amount.to_i32(),
    )
    .await;

    let _ = ctx
        .say(format!(
            "Успешно перевёл {} бебр {}",
            PrettyDecimal::comma3dot(amount),
            user.display_name()
        ))
        .await;

    if user_sbp.1 {
        let mut embed = serenity::CreateEmbed::default()
            .title(format!(
                "Получен перевод от {} суммой {} бебр.",
                ctx.author().display_name(),
                PrettyDecimal::comma3dot(amount)
            ))
            .colour(serenity::colours::branding::GREEN);

        if let Some(c) = comment {
            embed = embed.description(format!("Комментарий от отправителя: ```{c}```"));
        }

        let _ = user
            .dm(&ctx, serenity::CreateMessage::default().embed(embed))
            .await;
    }

    Ok(())
}

/// Отправить бебры пользователю с помощью СБП
#[poise::command(
    slash_command,
    ephemeral,
    rename = "перевод",
    check = "sbp_check",
    install_context = "User | Guild",
    interaction_context = "Guild | BotDm | PrivateChannel"
)]
pub async fn transfer_slash_command(
    ctx: Context<'_>,

    #[description = "Кому переводить"]
    #[rename = "кому"]
    user: serenity::User,

    #[description = "Сумма в бебрах"]
    #[rename = "сколько"]
    amount: f64,

    #[description = "Комментарий к переводу"]
    #[rename = "комментарий"]
    #[max_length = 50]
    comment: Option<String>,
) -> Result<(), Error> {
    transfer(ctx, user, amount, comment).await?;
    Ok(())
}

/// Отправить бебры пользователю с помощью СБП
#[poise::command(
    context_menu_command = "Перевод бебр",
    check = "sbp_check",
    ephemeral,
    install_context = "User | Guild",
    interaction_context = "Guild | BotDm | PrivateChannel"
)]
pub async fn transfer_context_menu_command(
    ctx: Context<'_>,
    #[description = "Кому переводить"] user: serenity::User,
) -> Result<(), Error> {
    let poise::Context::Application(app_ctx) = ctx else {
        return Ok(());
    };

    let modal = CreateQuickModal::new(format!("Перевод бебр пользователю {}", user.display_name()))
        .timeout(std::time::Duration::from_secs(300))
        .field(serenity::CreateInputText::new(
            serenity::InputTextStyle::Short,
            "Сумма перевода",
            "",
        ))
        .field(
            serenity::CreateInputText::new(
                serenity::InputTextStyle::Short,
                "Комментарий к переводу",
                "",
            )
            .max_length(50)
            .required(false),
        );

    let response = app_ctx
        .interaction
        .quick_modal(ctx.serenity_context(), modal)
        .await?;

    app_ctx
        .has_sent_initial_response
        .store(true, std::sync::atomic::Ordering::SeqCst);

    if let Some(response) = response {
        let Ok(amount) = response.inputs[0].parse::<f64>() else {
            response
                .interaction
                .create_response(
                    ctx.serenity_context(),
                    serenity::CreateInteractionResponse::Acknowledge,
                )
                .await?;
            ctx.say("Введите корректное число").await?;
            return Ok(());
        };

        let comment: Option<String> = Some(response.inputs[1].clone()).filter(|s| !s.is_empty());

        response
            .interaction
            .create_response(
                ctx.serenity_context(),
                serenity::CreateInteractionResponse::Acknowledge,
            )
            .await?;
        transfer(ctx, user, amount, comment).await?;
    }

    Ok(())
}
