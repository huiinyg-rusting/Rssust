use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use chrono::NaiveDate;
use rss::*;
use scraper::{Html, Selector};
use std::collections::{HashMap, HashSet};

/* Cohere 官方博客列表：SSR 完整、无官方 RSS，robots.txt 未禁止 /blog */
const SITE: &str = "https://cohere.com";

fn blog_pubdate(date_str: &str) -> Option<String> {
    NaiveDate::parse_from_str(date_str.trim(), "%b %d, %Y")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|d| d.and_utc().to_rfc2822())
}

pub async fn get(_para: HashMap<String, String>) -> Result<String, Error> {
    let url = format!("{}/blog", SITE);
    let html = fetch_reqwest_get_with_retry(&url, &[("User-Agent", UA_CHROME)]).await?;
    let doc = Html::parse_document(&html);

    let card_sel = Selector::parse("a.flex.flex-1.flex-col").map_err(|_| anyhow!("选择器无效"))?;
    let p_sel = Selector::parse("p").map_err(|_| anyhow!("选择器无效"))?;

    let mut seen = HashSet::new();
    let mut item_vec = Vec::new();
    for card in doc.select(&card_sel) {
        let Some(href) = card.value().attr("href") else {
            continue;
        };
        if !href.starts_with("/blog/")
            || href.starts_with("/blog/tag/")
            || href.starts_with("/blog/topic/")
        {
            continue;
        }

        let mut title = String::new();
        let mut description = String::new();
        let mut pub_date = None;
        for (i, p) in card.select(&p_sel).enumerate() {
            let text = p.text().collect::<String>().trim().to_string();
            if text.is_empty() {
                continue;
            }
            if i == 0 {
                title = text;
                continue;
            }
            if pub_date.is_none()
                && let Some(d) = blog_pubdate(&text)
            {
                pub_date = Some(d);
                continue;
            }
            if description.is_empty()
                && !text.to_lowercase().contains("min read")
                && blog_pubdate(&text).is_none()
            {
                description = text;
            }
        }
        if title.is_empty() {
            continue;
        }

        let link = resolve_url(href, &url);
        if !seen.insert(link.clone()) {
            continue;
        }

        let item = ItemBuilder::default()
            .title(Some(sanitize_xml_text(&title)))
            .link(Some(link.clone()))
            .guid(Some(
                GuidBuilder::default().value(link).permalink(true).build(),
            ))
            .pub_date(pub_date)
            .description(Some(sanitize_xml_text(&description)))
            .build();
        item_vec.push(item);
    }

    // 页面把置顶文章排在最前，这里按发布时间倒序，保证 feed 顺序稳定
    item_vec.sort_by(|a, b| {
        let key = |i: &Item| {
            i.pub_date()
                .and_then(|s| chrono::DateTime::parse_from_rfc2822(s).ok())
                .map(|d| d.timestamp())
        };
        key(b).cmp(&key(a))
    });

    let channel = ChannelBuilder::default()
        .title("Cohere Blog")
        .link(url)
        .description("Cohere 官方博客")
        .items(item_vec)
        .build();
    Ok(channel.to_string())
}
