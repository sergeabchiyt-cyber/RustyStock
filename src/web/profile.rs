//! The account page. Ported from OpenStock's `app/(root)/profile/page.tsx`,
//! `components/profile/` and `lib/actions/profile.actions.ts`.

use super::{
    App, AppError, Ctx, Flash, SignedIn,
    account::{GOALS, INDUSTRIES, RISKS, clean_name, countries, preferences},
    add_cookie, done, set_cookie,
    shell::{Page, avatar, starred},
    ui::{PASSWORD_RULES, Panel, Password, field, icon, input_class, panel, password_ok},
};
use crate::{auth, messages::Lang, numbers::month_year};
use axum::{
    extract::{Form, State},
    response::{IntoResponse, Redirect, Response},
};
use chrono::DateTime;
use maud::{Markup, html};
use serde::Deserialize;
use std::time::Duration;

/// Single-choice pills for short lists: every choice is visible and one tap away.
fn chips(
    lang: Lang,
    name: &str,
    label: &str,
    options: &[(&str, &'static str)],
    picked: &str,
) -> Markup {
    html! {
        fieldset class="flex flex-col gap-2" {
            legend class="form-label mb-2" { (label) }
            div class="flex flex-wrap gap-1.5" {
                @for (value, key) in options {
                    label class="chip" {
                        input type="radio" name=(name) value=(value) checked[*value == picked] class="sr-only";
                        (lang.t(key))
                    }
                }
            }
        }
    }
}

pub async fn show(SignedIn(ctx, user): SignedIn) -> Result<Response, AppError> {
    let (app, lang) = (&ctx.app, ctx.lang);
    let t = |key| lang.t(key);
    let lists = Page::load_lists(&ctx, &user).await?;
    let alerts = app.db.alerts(user.id).await?;
    let providers = app.db.providers(user.id).await?;
    let active = alerts.iter().filter(|alert| alert.triggered.is_none()).count();
    let alerts_label = if app.config.alerts_enabled() {
        "ProfilePage.statActiveAlerts"
    } else {
        "ProfilePage.statPausedAlerts"
    };
    let stats = [
        (t("ProfilePage.statWatching"), starred(&lists).len(), "star"),
        (t(alerts_label), active, "bell"),
    ];
    let mut methods: Vec<&str> =
        user.has_password.then(|| t("ProfilePage.methodCredential")).into_iter().collect();
    methods.extend(
        providers.iter().map(|id| auth::Provider::parse(id).map_or(id.as_str(), |it| it.label())),
    );
    let joined = DateTime::from_timestamp(user.created_at, 0).unwrap_or_default().date_naive();
    let since = lang.f("ProfilePage.memberSince", &[("date", month_year(lang, joined).into())]);
    let profile = &user.profile;

    let details = html! {
        form method="post" action="/profile" data-dirty class="flex flex-col gap-5 p-4" {
            (field("name", t("ProfileForm.nameLabel"), None, html! {
                input id="name" name="name" value=(user.name) required minlength="2" maxlength="80" autocomplete="name" placeholder=(t("ProfileForm.namePlaceholder")) class=(input_class());
            }))
            div class="flex flex-col gap-2" {
                label for="country" class="form-label" { (t("PreferenceFields.country")) }
                select id="country" name="country" autocomplete="country" aria-describedby="country-hint" class=(format!("select {}", input_class())) {
                    @for (code, name) in countries(lang) { option value=(code) selected[*code == profile.country] { (name) } }
                }
                p id="country-hint" class="text-[12.5px] text-faint" { (t("CountrySelect.hint")) }
            }
            (chips(lang, "investmentGoals", t("PreferenceFields.investmentGoal"), &GOALS, &profile.goal))
            (chips(lang, "riskTolerance", t("PreferenceFields.riskTolerance"), &RISKS, &profile.risk))
            (chips(lang, "preferredIndustry", t("PreferenceFields.preferredIndustry"), &INDUSTRIES, &profile.industry))
            div class="flex items-center gap-3 pt-1" {
                button type="submit" class="btn btn-primary" { (t("ProfileForm.submit")) }
                span data-clean hidden class="text-[13px] text-faint" { (t("ProfileForm.upToDate")) }
            }
        }
    };
    let password = html! {
        form method="post" action="/profile/password" class="flex flex-col gap-4 p-4" {
            @if user.has_password {
                (field("currentPassword", t("PasswordForm.currentLabel"), None,
                    Password { id: "currentPassword", placeholder: t("PasswordForm.currentPlaceholder"), new: false, class: input_class() }.show(lang)))
            }
            (field("newPassword", t("PasswordForm.newLabel"), None,
                Password { id: "newPassword", placeholder: t("PasswordForm.newPlaceholder"), new: true, class: input_class() }.show(lang)))
            ul class="grid grid-cols-2 gap-x-4 gap-y-1.5" data-rules="newPassword" {
                @for (rule, key) in PASSWORD_RULES {
                    li data-rule=(rule) class="group flex items-center gap-2 text-xs text-faint data-met:text-up" {
                        span class="size-3.5 flex-none rounded-full border border-line-strong group-data-met:hidden" {}
                        (icon("check", "hidden size-3.5 flex-none group-data-met:block"))
                        (t(key))
                    }
                }
            }
            button type="submit" class="btn btn-ghost self-start" {
                (t(if user.has_password { "PasswordForm.submit" } else { "ProfilePage.setPassword" }))
            }
        }
    };
    let body = html! {
        section class="hatch" {
            div class="card flex flex-wrap items-center gap-4 px-4 py-4" {
                (avatar(&user.name, "size-12 rounded-[8px] text-[19px] shadow-[inset_0_0_0_1px_var(--brand-line),0_0_24px_var(--os-tint)]"))
                div class="min-w-0 flex-1" {
                    h1 dir="auto" class="page-title truncate text-[20px] rtl:text-right" { (user.name) }
                    p class="page-sub [overflow-wrap:anywhere]" { (user.email) " · " (since) }
                }
            }
            div class="bento mt-1" {
                @for (label, value, name) in stats {
                    div class="bento-tile col-span-6 gap-3" {
                        div class="bento-head" { span class="bento-ico" { (icon(name, "")) } (label) }
                        p class="bento-value" { (value) }
                    }
                }
            }
        }
        div class="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_minmax(320px,420px)]" {
            div class="flex min-w-0 flex-col gap-4" {
                (panel(t("ProfilePage.detailsTitle"), details))
                @if app.mailer.is_some() {
                    (panel(t("ProfilePage.digestTitle"), html! {
                        form method="post" action="/profile/digest" class="flex flex-wrap items-center justify-between gap-3 p-4" {
                            label class="flex items-center gap-3" {
                                input type="checkbox" name="on" value="1" checked[user.digest] class="size-4 accent-brand";
                                (t("ProfilePage.digestLabel"))
                            }
                            button type="submit" class="btn btn-ghost" { (t("Common.save")) }
                        }
                    }))
                }
            }
            div class="flex min-w-0 flex-col gap-4" {
                (panel(t("ProfilePage.signInMethodsTitle"), html! {
                    ul class="row-list" {
                        @for name in &methods {
                            li class="flex items-center gap-3 px-3.5 py-3" {
                                span class="bento-ico" { (icon("key-round", "")) }
                                span class="flex-1 font-semibold" { (name) }
                                span class="pill is-brand" { (t("ProfilePage.connected")) }
                            }
                        }
                    }
                }))
                (Panel { title: t("ProfilePage.passwordTitle"), sub: Some(html! { (t("ProfilePage.passwordSub")) }), ..Panel::default() }.show(password))
                (Panel { title: t("ProfilePage.deleteTitle"), sub: Some(html! { (t("ProfilePage.deleteSub")) }), ..Panel::default() }.show(html! {
                    form method="post" action="/profile/delete" class="flex flex-col gap-4 p-4" {
                        (field("confirm", t("ProfilePage.deleteLabel"), None, html! {
                            input id="confirm" name="confirm" type="email" required autocomplete="off" dir="ltr" placeholder=(user.email) class=(input_class());
                        }))
                        button type="submit" class="btn btn-ghost self-start text-down" { (t("ProfilePage.deleteSubmit")) }
                    }
                }))
            }
        }
    };
    Ok(Page { title: t("ProfilePage.metaTitle"), user: &user, lists: &lists }.show(&ctx, body))
}

fn answer(ctx: &Ctx, flash: Flash) -> Response {
    done(ctx, "/profile", flash)
}

#[derive(Deserialize)]
pub struct Details {
    #[serde(default)]
    name: String,
    #[serde(default)]
    country: String,
    #[serde(default, rename = "investmentGoals")]
    goal: String,
    #[serde(default, rename = "riskTolerance")]
    risk: String,
    #[serde(default, rename = "preferredIndustry")]
    industry: String,
}

pub async fn save(
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<Details>,
) -> Result<Response, AppError> {
    let Some(name) = clean_name(&form.name) else {
        return Ok(answer(&ctx, Flash::bad("Errors.nameLength", [])));
    };
    let profile = match preferences(&form.country, &form.goal, &form.risk, &form.industry) {
        Ok(profile) => profile,
        Err(key) => return Ok(answer(&ctx, Flash::bad(key, []))),
    };
    ctx.app.db.update_profile(user.id, name, profile).await?;
    Ok(answer(&ctx, Flash::good("ProfileForm.saved", [])))
}

#[derive(Deserialize)]
pub struct ChangePassword {
    #[serde(default, rename = "currentPassword")]
    current: String,
    #[serde(default, rename = "newPassword")]
    new: String,
}

pub async fn change_password(
    State(app): State<App>,
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<ChangePassword>,
) -> Result<Response, AppError> {
    if !password_ok(&form.new) {
        return Ok(answer(&ctx, Flash::bad("Errors.passwordRules", [])));
    }
    if user.has_password {
        if !app.limiter.allow(format!("password {}", user.id), 10, Duration::from_secs(600)) {
            return Ok(answer(&ctx, Flash::bad("Errors.tooManyAttempts", [])));
        }
        let stored = app.db.password_hash(user.email).await?.and_then(|(_, hash)| hash);
        if form.current.len() > auth::PASSWORD_MAX
            || !auth::check_password(form.current, stored).await
        {
            return Ok(answer(&ctx, Flash::bad("Errors.currentPasswordWrong", [])));
        }
    }
    let hash = auth::hash_password(form.new).await;
    app.db.set_password(user.id, hash, ctx.session.clone()).await?;
    Ok(answer(&ctx, Flash::good("PasswordForm.changed", [])))
}

#[derive(Deserialize)]
pub struct DigestChoice {
    on: Option<String>,
}

pub async fn save_digest(
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<DigestChoice>,
) -> Result<Response, AppError> {
    ctx.app.db.set_digest(user.id, form.on.is_some()).await?;
    Ok(answer(&ctx, Flash::good("ProfileForm.saved", [])))
}

#[derive(Deserialize)]
pub struct DeleteAccount {
    #[serde(default)]
    confirm: String,
}

pub async fn delete(
    State(app): State<App>,
    SignedIn(ctx, user): SignedIn,
    Form(form): Form<DeleteAccount>,
) -> Result<Response, AppError> {
    if form.confirm.trim().to_lowercase() != user.email.to_lowercase() {
        return Ok(answer(&ctx, Flash::bad("ProfilePage.deleteMismatch", [])));
    }
    app.db.delete_user(user.id).await?;
    let mut response = Redirect::to("/").into_response();
    add_cookie(&mut response, set_cookie(&app, "session", "", 0));
    Ok(response)
}
