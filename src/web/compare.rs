//! The guides at `/compare`. Ported from OpenStock's `app/(marketing)/compare/` and
//! `components/site-pages/info/`; the texts in `data/guides.json` are its own, with the facts
//! changed to RustyStock's.

use super::{
    AppError, Ctx,
    site::{
        self, SitePage, button, divider, heading, mark_icon, marks_above, marks_below, page_head,
        reveal, second_button, text_link,
    },
};
use crate::tickers;
use axum::{extract::Path, response::Response};
use maud::{Markup, html};
use serde::Deserialize;
use serde_json::json;
use std::sync::LazyLock;

#[derive(Deserialize)]
pub struct Guide {
    pub slug: String,
    kicker: String,
    pub title: String,
    /// The last words of the title, set in the accent.
    accent: String,
    description: String,
    lede: String,
    sections: Vec<Section>,
    faqs: Vec<Faq>,
}

#[derive(Deserialize)]
struct Section {
    heading: String,
    paragraphs: Vec<String>,
}

#[derive(Deserialize)]
struct Faq {
    question: String,
    answer: String,
}

pub static GUIDES: LazyLock<Vec<Guide>> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../data/guides.json")).expect("guides.json")
});

const CELL_LINK: &str = "os-row-hover group flex h-full flex-col gap-2 p-[var(--cell)] !-outline-offset-2 active:bg-[var(--tint-strong)]";

/// A grid cell that is one link.
pub fn cell_link(href: &str, body: Markup) -> Markup {
    let rel = href.starts_with("http").then_some("noopener");
    html! { a href=(href) rel=[rel] class=(CELL_LINK) { (body) } }
}

/// A ruled grid of `li` cells. Each draws its right and bottom line and the outermost ones are
/// clipped, so the rails show through. `flush`: no top line, under something already ruled.
pub fn cell_grid(flush: bool, columns: &str, class: &str, cells: Markup) -> Markup {
    let top = if flush { "" } else { "os-rule-t" };
    html! {
        div class=(format!("os-container os-rule-b overflow-hidden {top} {class}")) {
            ul class=(format!("-mb-px -mr-px grid [&>li]:min-w-0 [&>li]:border-b [&>li]:border-r [&>li]:border-[var(--line)] {columns}")) { (cells) }
        }
    }
}

const NAME: &str = "os-h4 underline-offset-4 group-hover:underline group-focus-visible:underline";

fn guide_cell(at: usize, guide: &Guide, body: Markup) -> Markup {
    cell_link(
        &format!("/compare/{}", guide.slug),
        html! {
            span class="os-mono text-[var(--muted)]" { span class="text-[var(--accent)]" { (format!("{:02}", at + 1)) } " · " (guide.kicker) }
            (body)
        },
    )
}

/// The last block: sign up on one side, a few companies to look up on the other.
fn closing() -> Markup {
    let examples = ["AAPL", "MSFT", "NVDA", "AMZN", "JPM", "XOM"];
    html! {
        div class="os-container os-rule-t os-rule-b mb-[var(--space-section-phone)] grid min-[996px]:grid-cols-2" {
            (marks_above()) (marks_below())
            div class="flex flex-col items-start gap-6 px-[var(--cell)] py-8 min-[996px]:py-10" {
                p data-kind="rise" class="os-reveal os-read" {
                    b { "Use RustyStock free." } " A free account opens the charts, the filings of large US companies and a watchlist. RustyStock is not a broker and this is not investment advice."
                }
                (button("/sign-up", html! { "Create a free account" }))
            }
            div class="flex flex-col gap-6 border-[var(--line)] px-[var(--cell)] py-8 max-[995px]:border-t min-[996px]:border-l min-[996px]:py-10" {
                h2 class="os-h4" { "Look up a company" }
                ul class="flex flex-wrap gap-2" {
                    @for ticker in examples.iter().filter_map(|symbol| tickers::find(symbol)) {
                        li {
                            a href=(ticker.path()) class="os-chip !min-h-11 transition-[background-color,scale] duration-[var(--dur-short)] hover:bg-[var(--tint-strong)] active:scale-95 motion-reduce:transition-none" {
                                span class="text-[var(--accent)]" { (ticker.symbol) } " " (ticker.name)
                            }
                        }
                    }
                }
            }
        }
    }
}

pub async fn index(ctx: Ctx) -> Response {
    let lead = html! { b { "Short, factual pages for the questions people actually ask." } " Charts are TradingView widgets, and a free account opens them." };
    let actions = html! {
        (button("/sign-in", html! { "Get started free" }))
        (second_button("/s", html! { "Browse US stocks" }))
    };
    let cells = html! {
        @for (at, guide) in GUIDES.iter().enumerate() {
            li { (guide_cell(at, guide, html! { h2 class=(NAME) { (guide.title) } span class="os-desc" { (guide.description) } })) }
        }
    };
    let body = html! {
        (page_head("What RustyStock is", "for.", lead, Some(actions)))
        (cell_grid(true, "min-[640px]:grid-cols-2 min-[996px]:grid-cols-3", "mb-[var(--space-section-phone)] min-[996px]:mb-[var(--space-section)]", cells))
        (closing())
    };
    SitePage {
        title: "Guides",
        description: "What RustyStock is and is not: an open-source stock tracker with TradingView charts, a watchlist, price alerts, and self-hosting. Honest comparisons, free to read.",
        canonical: Some("/compare"),
        ..SitePage::default()
    }
    .show(&ctx, body)
}

pub async fn guide(ctx: Ctx, Path(slug): Path<String>) -> Result<Response, AppError> {
    let Some(guide) = GUIDES.iter().find(|guide| guide.slug == slug) else {
        return Ok(site::not_found(ctx).await);
    };
    let base = &ctx.app.config.base_url;
    let path = format!("/compare/{slug}");
    let crumb = |position: u32, name: &str, path: &str| {
        json!({ "@type": "ListItem", "position": position, "name": name, "item": format!("{base}{path}") })
    };
    let questions: Vec<_> = guide
        .faqs
        .iter()
        .map(|faq| {
            let answer = json!({ "@type": "Answer", "text": faq.answer });
            json!({ "@type": "Question", "name": faq.question, "acceptedAnswer": answer })
        })
        .collect();
    let structured = json!({
        "@context": "https://schema.org",
        "@graph": [
            { "@type": "BreadcrumbList", "itemListElement": [
                crumb(1, "RustyStock", "/"), crumb(2, "Guides", "/compare"), crumb(3, &guide.title, &path),
            ] },
            { "@type": "FAQPage", "mainEntity": questions },
        ],
    });
    let source = ctx.app.config.source_url.as_deref().filter(|_| {
        ["free-tradingview-alternative", "self-hosted-stock-tracker"].contains(&guide.slug.as_str())
    });
    let title = guide.title.strip_suffix(&guide.accent).unwrap_or(&guide.title);
    let chip = |href: &str, label: &str| {
        html! { li { a href=(href) class="os-chip !min-h-10 transition-[background-color,scale] duration-[var(--dur-short)] hover:bg-[var(--tint-strong)] active:scale-95 motion-reduce:transition-none" { (label) } } }
    };
    let others = GUIDES.iter().enumerate().filter(|(_, other)| other.slug != guide.slug);
    let body = html! {
        nav aria-label="Breadcrumb" class="os-container os-rule-b" {
            ol class="os-mono flex flex-wrap gap-x-2 px-[var(--cell)] py-3 text-[var(--muted)]" {
                li { a href="/" class="os-link os-link--ink" { "RustyStock" } }
                li class="before:mr-2 before:content-['/']" { a href="/compare" class="os-link os-link--ink" { "Guides" } }
                li aria-current="page" class="max-[767px]:sr-only before:mr-2 before:content-['/']" { (guide.title) }
            }
        }
        div class="os-container os-rule-b grid min-[996px]:grid-cols-2" {
            (marks_below())
            h1 class="os-h1 os-rise px-[var(--cell)] pb-4 pt-8 [overflow-wrap:anywhere] min-[996px]:self-center min-[996px]:py-14" { (title) span class="os-accent" { (guide.accent) } }
            div class="os-rise flex flex-col justify-center gap-6 px-[var(--cell)] pb-8 [--delay:90ms] min-[996px]:border-l min-[996px]:border-[var(--line)] min-[996px]:py-14" {
                p class="os-read" { (guide.lede) }
                div class="flex flex-wrap gap-2" {
                    (button("/sign-in", html! { "Get started free" }))
                    (second_button("/s", html! { "Browse US stocks" }))
                }
            }
        }
        nav aria-label="On this page" class="os-container" {
            ul class="flex flex-wrap gap-2 p-[var(--cell)]" {
                @for (at, section) in guide.sections.iter().enumerate() { (chip(&format!("#part-{}", at + 1), &section.heading)) }
                (chip("#questions", "Questions"))
            }
        }
        section class="os-section" aria-label=(guide.title) {
            (divider(1, &guide.kicker, 3))
            div class="os-container" {
                @for (at, section) in guide.sections.iter().enumerate() {
                    @let id = format!("part-{}", at + 1);
                    section id=(id) aria-labelledby=(format!("{id}-h")) class="os-rule-b grid min-[996px]:grid-cols-12" {
                        h2 id=(format!("{id}-h")) class="os-h4 px-[var(--cell)] pt-6 min-[996px]:col-span-4 min-[996px]:py-8" { (section.heading) }
                        (reveal("rise", 0, "flex flex-col gap-4 px-[var(--cell)] pb-6 pt-3 min-[996px]:col-span-8 min-[996px]:border-l min-[996px]:border-[var(--line)] min-[996px]:py-8", html! {
                            @for paragraph in &section.paragraphs { p class="os-desc max-w-[640px] !leading-7 [overflow-wrap:anywhere]" { (paragraph) } }
                        }))
                    }
                }
            }
        }
        section id="questions" class="os-section" aria-labelledby="questions-h" {
            (divider(2, "Questions", 3))
            div class="os-container os-rule-b grid min-[996px]:grid-cols-12" {
                div class="flex flex-col items-start gap-3 px-[var(--cell)] py-6 min-[996px]:col-span-4" {
                    h2 id="questions-h" class="os-h4" { "Questions" }
                    @if let Some(url) = source { span class="os-label" { (text_link(url, "Read the source")) } }
                    span class="os-label" { a href="/compare" class="os-link os-link--ink" { "All guides" } }
                }
                div class="min-w-0 border-[var(--line)] max-[995px]:border-t min-[996px]:col-span-8 min-[996px]:border-l" {
                    @for faq in &guide.faqs {
                        details class="group border-[var(--line)] [&+details]:border-t" {
                            summary class="os-row-hover flex min-h-14 cursor-pointer list-none items-center justify-between gap-4 px-[var(--cell)] py-4 font-medium !-outline-offset-2 active:bg-[var(--tint-strong)] [&::-webkit-details-marker]:hidden" {
                                (faq.question)
                                (mark_icon("plus", "size-4 shrink-0 text-[var(--accent)] transition-[rotate] duration-[var(--dur-base)] group-open:rotate-45 motion-reduce:transition-none"))
                            }
                            p class="os-desc max-w-[688px] px-[var(--cell)] pb-6 !leading-7 [overflow-wrap:anywhere]" { (faq.answer) }
                        }
                    }
                }
            }
        }
        section class="os-section" {
            (divider(3, "Guides", 3))
            div class="os-container os-head" { (heading("Other", "guides.", "pb-2")) }
            (cell_grid(false, "min-[768px]:grid-cols-6", "", html! {
                @for (place, (at, other)) in others.enumerate() {
                    li class=(if place < 3 { "min-[768px]:col-span-2" } else { "min-[768px]:col-span-3" }) {
                        (guide_cell(at, other, html! { h3 class=(NAME) { (other.title) } }))
                    }
                }
            }))
        }
        (closing())
    };
    Ok(SitePage {
        title: &guide.title,
        description: &guide.description,
        canonical: Some(&path),
        structured: Some(structured),
        translated: false,
    }
    .show(&ctx, body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_title_ends_in_its_accent() {
        assert_eq!(GUIDES.len(), 6);
        for guide in GUIDES.iter() {
            assert!(guide.title.ends_with(&guide.accent), "{}", guide.slug);
            assert!(!guide.sections.is_empty() && !guide.faqs.is_empty(), "{}", guide.slug);
        }
    }
}
