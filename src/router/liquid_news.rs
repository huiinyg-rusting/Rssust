use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use chrono::NaiveDate;
use rss::*;
use scraper::{Html, Selector};
use std::collections::{HashMap, HashSet};

/* Liquid AI 官方新闻列表：SSR 完整、无官方 RSS，robots.txt 为 Allow: / */
const SITE: &str = "https://www.liquid.ai";

fn iso_pubdate(date_str: &str) -> Option<(NaiveDate, String)> {
    let date = NaiveDate::parse_from_str(date_str.trim(), "%Y-%m-%d").ok()?;
    let rss = date.and_hms_opt(0, 0, 0)?.and_utc().to_rfc2822();
    Some((date, rss))
}

pub async fn get(para: HashMap<String, String>) -> Result<String, Error> {
    let limit = opt_usize(&para, "limit", 20).min(100);
    let url = format!("{SITE}/news");
    let html = fetch_reqwest_get_with_retry(&url, &[("User-Agent", UA_CHROME)]).await?;
    let doc = Html::parse_document(&html);

    // 首页新闻行均为 li.border-border，行内含 time 与标题链接
    let row_sel = Selector::parse("li.border-border").map_err(|_| anyhow!("选择器无效"))?;
    let time_sel = Selector::parse("time[datetime]").map_err(|_| anyhow!("选择器无效"))?;
    let link_sel = Selector::parse("a[href]").map_err(|_| anyhow!("选择器无效"))?;

    let mut seen = HashSet::new();
    let mut item_vec: Vec<(NaiveDate, Item)> = Vec::new();
    for row in doc.select(&row_sel) {
        let Some(date_str) = row
            .select(&time_sel)
            .next()
            .and_then(|elem| elem.value().attr("datetime"))
        else {
            continue;
        };
        let Some((date, pub_date)) = iso_pubdate(date_str) else {
            continue;
        };

        // 标题链接可能是站内 /blog/，也可能是 WSJ、arXiv 等外链
        let mut entry = None;
        for link in row.select(&link_sel) {
            let title = link.text().collect::<String>().trim().to_string();
            if title.is_empty() {
                continue;
            }
            if let Some(href) = link.value().attr("href") {
                entry = Some((href.to_string(), title));
                break;
            }
        }
        let Some((href, title)) = entry else {
            continue;
        };

        let link = resolve_url(&href, &url);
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
            .build();
        item_vec.push((date, item));
    }

    item_vec.sort_by(|a, b| b.0.cmp(&a.0));
    item_vec.truncate(limit);

    let channel = ChannelBuilder::default()
        .title("Liquid AI News")
        .link(url)
        .description("Liquid AI 官方新闻")
        .items(
            item_vec
                .into_iter()
                .map(|(_, item)| item)
                .collect::<Vec<_>>(),
        )
        .build();
    Ok(channel.to_string())
}
