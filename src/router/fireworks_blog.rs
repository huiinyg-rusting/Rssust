use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use chrono::NaiveDate;
use rss::*;
use scraper::{Html, Selector};
use std::collections::{HashMap, HashSet};

/* Fireworks AI 官方博客列表：SSR 完整、无官方 RSS，robots.txt 全站允许 */
const SITE: &str = "https://fireworks.ai";

fn blog_pubdate(date_str: &str) -> Option<String> {
    NaiveDate::parse_from_str(&date_str.trim().to_lowercase(), "%d %b, %Y")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
        .map(|d| d.and_utc().to_rfc2822())
}

pub async fn get(_para: HashMap<String, String>) -> Result<String, Error> {
    let url = format!("{}/blog", SITE);
    let html = fetch_reqwest_get_with_retry(&url, &[("User-Agent", UA_CHROME)]).await?;
    let doc = Html::parse_document(&html);

    let card_sel = Selector::parse("a[href^=\"/blog/\"]").map_err(|_| anyhow!("选择器无效"))?;
    let title_sel = Selector::parse("h3").map_err(|_| anyhow!("选择器无效"))?;
    let span_sel = Selector::parse("span").map_err(|_| anyhow!("选择器无效"))?;
    let desc_sel = Selector::parse("div.font-sans p").map_err(|_| anyhow!("选择器无效"))?;

    let mut seen = HashSet::new();
    let mut item_vec = Vec::new();
    for card in doc.select(&card_sel) {
        let Some(href) = card.value().attr("href") else {
            continue;
        };
        if href.starts_with("/blog/page")
            || href.starts_with("/blog/tag")
            || href.starts_with("/blog/category")
        {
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

        let mut pub_date = None;
        for span in card.select(&span_sel) {
            let text = span.text().collect::<String>();
            if let Some(d) = blog_pubdate(&text) {
                pub_date = Some(d);
                break;
            }
        }

        let description = card
            .select(&desc_sel)
            .next()
            .map(|el| el.text().collect::<String>().trim().to_string())
            .unwrap_or_default();

        // 页面同一篇文章有时同时出现带/不带尾斜杠的链接，统一后再去重
        let link = resolve_url(href, &url);
        let link = link.trim_end_matches('/').to_string();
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

    if item_vec.is_empty() {
        return Err(anyhow!("没有抓取到任何文章"));
    }

    // 页面置顶文章会打乱时间顺序，这里按发布时间倒序
    item_vec.sort_by(|a, b| {
        let key = |i: &Item| {
            i.pub_date()
                .and_then(|s| chrono::DateTime::parse_from_rfc2822(s).ok())
                .map(|d| d.timestamp())
        };
        key(b).cmp(&key(a))
    });

    let channel = ChannelBuilder::default()
        .title("Fireworks AI Blog")
        .link(url)
        .description("Fireworks AI 官方博客")
        .items(item_vec)
        .build();
    Ok(channel.to_string())
}
