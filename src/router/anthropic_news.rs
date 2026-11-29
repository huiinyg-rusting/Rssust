use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use chrono::NaiveDate;
use rss::*;
use scraper::{Html, Selector};
use std::collections::HashMap;

/* Anthropic 官方新闻列表：SSR 完整、无官方 RSS，robots.txt 未禁止 /news */
const SITE: &str = "https://www.anthropic.com";

pub async fn get(_para: HashMap<String, String>) -> Result<String, Error> {
    let url = format!("{}/news", SITE);
    let html = fetch_reqwest_get_with_headers(&url, &[("User-Agent", UA_CHROME)]).await?;
    let doc = Html::parse_document(&html);

    let row_sel = Selector::parse("li[data-listing-row]").map_err(|_| anyhow!("选择器无效"))?;
    let link_sel = Selector::parse("a.bxgyUW_title-link").map_err(|_| anyhow!("选择器无效"))?;
    let title_sel = Selector::parse("h3").map_err(|_| anyhow!("选择器无效"))?;
    let desc_sel = Selector::parse("div.bxgyUW_description").map_err(|_| anyhow!("选择器无效"))?;
    let date_sel = Selector::parse("div.bxgyUW_date time").map_err(|_| anyhow!("选择器无效"))?;

    let mut item_vec = Vec::new();
    for row in doc.select(&row_sel) {
        let Some(link_el) = row.select(&link_sel).next() else {
            continue;
        };
        let Some(href) = link_el.value().attr("href") else {
            continue;
        };
        let title = link_el
            .select(&title_sel)
            .next()
            .map(|e| e.text().collect::<String>().trim().to_string())
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let link = resolve_url(href, &url);
        let description = row
            .select(&desc_sel)
            .next()
            .map(|e| e.text().collect::<String>().trim().to_string())
            .unwrap_or_default();
        let pub_date = row
            .select(&date_sel)
            .next()
            .map(|e| e.text().collect::<String>().trim().to_string())
            .and_then(|s| NaiveDate::parse_from_str(&s, "%b %d, %Y").ok())
            .and_then(|d| d.and_hms_opt(0, 0, 0))
            .map(|d| d.and_utc().to_rfc2822());

        let item = ItemBuilder::default()
            .title(Some(sanitize_xml_text(&title)))
            .link(Some(link))
            .pub_date(pub_date)
            .description(Some(sanitize_xml_text(&description)))
            .build();
        item_vec.push(item);
    }

    let channel = ChannelBuilder::default()
        .title("Anthropic News")
        .link(url)
        .description("Anthropic 官方新闻")
        .items(item_vec)
        .build();
    Ok(channel.to_string())
}
