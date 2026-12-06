use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use chrono::NaiveDate;
use rss::*;
use scraper::{Html, Selector};
use std::collections::HashMap;

/* Groq 官方博客/新闻列表：SSR 完整、无官方 RSS，robots.txt 未禁止 /blog 与 /newsroom */
const SITE: &str = "https://groq.com";

fn iso_pubdate(date_str: &str) -> Option<String> {
    NaiveDate::parse_from_str(date_str.trim(), "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|d| d.and_utc().to_rfc2822())
}

pub async fn get(_para: HashMap<String, String>) -> Result<String, Error> {
    let url = format!("{}/blog", SITE);
    let html = fetch_reqwest_get_with_retry(&url, &[("User-Agent", UA_CHROME)]).await?;
    let doc = Html::parse_document(&html);

    let card_sel = Selector::parse("li[data-post-key]").map_err(|_| anyhow!("选择器无效"))?;
    let title_sel = Selector::parse("h2").map_err(|_| anyhow!("选择器无效"))?;
    let date_sel = Selector::parse("time[datetime]").map_err(|_| anyhow!("选择器无效"))?;
    let category_sel =
        Selector::parse("span[class*=\"PostCard_pill\"]").map_err(|_| anyhow!("选择器无效"))?;

    let mut item_vec = Vec::new();
    for card in doc.select(&card_sel) {
        let Some(href) = card.value().attr("data-post-key") else {
            continue;
        };
        if !href.starts_with("/blog/") && !href.starts_with("/newsroom/") {
            continue;
        }

        let title = card
            .select(&title_sel)
            .next()
            .map(|el| el.text().collect::<String>().trim().to_string())
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }

        let pub_date = card
            .select(&date_sel)
            .next()
            .and_then(|el| el.value().attr("datetime"))
            .and_then(iso_pubdate);
        let category = card
            .select(&category_sel)
            .next()
            .map(|el| el.text().collect::<String>().trim().to_string())
            .filter(|s| !s.is_empty());

        let link = resolve_url(href, &url);
        let mut item_builder = ItemBuilder::default();
        item_builder
            .title(Some(sanitize_xml_text(&title)))
            .link(Some(link.clone()))
            .guid(Some(
                GuidBuilder::default().value(link).permalink(true).build(),
            ))
            .pub_date(pub_date);
        if let Some(category) = category {
            item_builder.categories(vec![Category {
                name: sanitize_xml_text(&category),
                domain: None,
            }]);
        }
        item_vec.push(item_builder.build());
    }

    if item_vec.is_empty() {
        return Err(anyhow!("没有抓取到任何文章"));
    }

    // 页面按栏目混排，这里按发布时间倒序，保证 feed 顺序稳定
    item_vec.sort_by(|a, b| {
        let key = |i: &Item| {
            i.pub_date()
                .and_then(|s| chrono::DateTime::parse_from_rfc2822(s).ok())
                .map(|d| d.timestamp())
        };
        key(b).cmp(&key(a))
    });

    let channel = ChannelBuilder::default()
        .title("Groq Blog")
        .link(url)
        .description("Groq 官方博客与新闻")
        .items(item_vec)
        .build();
    Ok(channel.to_string())
}
