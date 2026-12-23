use super::{
    Ctx,
    layout::{Nav, Page},
    markets,
};
use crate::{i18n::m, market::universe};
use axum::response::{IntoResponse, Redirect, Response};
use maud::html;

pub async fn home(ctx: Ctx) -> Response {
    if ctx.user.is_some() {
        return Redirect::to("/markets").into_response();
    }
    let market = universe::market("us").expect("the US market exists");
    let view = markets::load(&ctx, market).await;
    let t = |message| ctx.t(message);
    let features = [
        (m::FEATURE_CHARTS, m::FEATURE_CHARTS_TEXT),
        (m::FEATURE_FUNDAMENTALS, m::FEATURE_FUNDAMENTALS_TEXT),
        (m::FEATURE_LISTS, m::FEATURE_LISTS_TEXT),
        (m::FEATURE_ALERTS, m::FEATURE_ALERTS_TEXT),
        (m::FEATURE_DIGEST, m::FEATURE_DIGEST_TEXT),
        (m::FEATURE_OWN, m::FEATURE_OWN_TEXT),
    ];
    let body = html! {
        section class="intro" {
            h1 { (t(m::LANDING_TITLE)) }
            div {
                p { (t(m::LANDING_TEXT)) }
                p class="actions" {
                    @if ctx.app.config.allow_signups { a class="button" href="/sign-up" { (t(m::SIGN_UP)) } }
                    a class="button quiet" href="/markets" { (t(m::LOOK_AROUND)) }
                }
            }
        }
        @if let Some(view) = &view {
            (markets::index_strip(&ctx, market, view))
            (markets::heatmap(&ctx, market, view))
        }
        nav class="market-links" aria-label=(t(m::MARKETS)) {
            @for market in universe::MARKETS.iter() {
                a href=(format!("/markets/{}", market.id)) { (t(market.name)) }
            }
        }
        section class="features" {
            h2 { (t(m::FEATURES_TITLE)) }
            dl {
                @for (name, text) in features {
                    div { dt { (t(name)) } dd { (t(text)) } }
                }
            }
        }
    };
    let page = Page { description: Some(t(m::LANDING_TEXT)), ..Page::new("RustyStock", Nav::None) };
    page.render(&ctx, body).into_response()
}
