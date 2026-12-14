use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use chrono::NaiveDate;
use rss::*;
use scraper::{Html, Selector};
use std::collections::{HashMap, HashSet};

/* LlamaIndex 官方博客：SSR 完整、无官方 RSS，robots.txt 为 Allow: / */
const SITE: &str = "https://www.llamaindex.ai";

fn iso_pubdate(date_str: &str) -> Option<(NaiveDate, String)> {
    let date = NaiveDate::parse_from_str(date_str.trim(), "%Y-%m-%d").ok()?;
    let rss = date.and_hms_opt(0, 0, 0)?.and_utc().to_rfc2822();
    Some((date, rss))
}

pub async fn get(para: HashMap<String, String>) -> Result<String, Error> {
    let limit = opt_usize(&para, "limit", 20).min(100);
    let url = format!("{SITE}/blog");
    let html = fetch_reqwest_get_with_retry(&url, &[("User-Agent", UA_CHROME)]).await?;
    let doc = Html::parse_document(&html);

    // 列表所有文章都在首屏 DOM 中（含被筛选隐藏的 li.bpost），无需翻页
    let card_sel = Selector::parse("li.bpost").map_err(|_| anyhow!("选择器无效"))?;
    let link_sel = Selector::parse("a[href]").map_err(|_| anyhow!("选择器无效"))?;
    let time_sel = Selector::parse("time[datetime]").map_err(|_| anyhow!("选择器无效"))?;
    let title_sel = Selector::parse("span.bpost__title").map_err(|_| anyhow!("选择器无效"))?;

    let mut seen = HashSet::new();
    let mut item_vec: Vec<(NaiveDate, Item)> = Vec::new();
    for card in doc.select(&card_sel) {
        let Some(href) = card
            .select(&link_sel)
            .next()
            .and_then(|elem| elem.value().attr("href"))
        else {
            continue;
        };
        if !href.starts_with("/blog/")
            || href.starts_with("/blog/tag/")
            || href.starts_with("/blog/topic/")
        {
            continue;
        }

        // 少数早期 SEO 页面在列表页没有日期，直接跳过
        let Some(date_str) = card
            .select(&time_sel)
            .next()
            .and_then(|elem| elem.value().attr("datetime"))
        else {
            continue;
        };
        let Some((date, pub_date)) = iso_pubdate(date_str) else {
            continue;
        };

        let Some(title) = card
            .select(&title_sel)
            .next()
            .map(|elem| elem.text().collect::<String>().trim().to_string())
        else {
            continue;
        };
        if title.is_empty() {
            continue;
        }

        // data-search 存放卡片摘要，截断避免 feed 过大
        let description = card
            .value()
            .attr("data-search")
            .map(|text| truncate(text.trim(), 500))
            .unwrap_or_default();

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
            .pub_date(Some(pub_date))
            .description(Some(sanitize_xml_text(&description)))
            .build();
        item_vec.push((date, item));
    }

    item_vec.sort_by(|a, b| b.0.cmp(&a.0));
    item_vec.truncate(limit);

    let channel = ChannelBuilder::default()
        .title("LlamaIndex Blog")
        .link(url)
        .description("LlamaIndex 官方博客")
        .items(
            item_vec
                .into_iter()
                .map(|(_, item)| item)
                .collect::<Vec<_>>(),
        )
        .build();
    Ok(channel.to_string())
}
