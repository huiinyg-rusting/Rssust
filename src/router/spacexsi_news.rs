use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use chrono::NaiveDate;
use rss::*;
use scraper::{Html, Selector};
use std::collections::{HashMap, HashSet};

/* SpaceX Super Intelligence（x.ai/news 现 308 跳转至此）新闻列表：
SSR 完整、无官方 RSS，robots.txt 为 Allow: / */
const SITE: &str = "https://spacexsi.com";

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

    // 页面由 1 张置顶卡、2 张次卡（li）和 34 行归档组成；
    // 底部时间轴也复用 <li> 与 /news/ 链接，但 data-track 为 news.timeline.*，需排除。
    let card_sel = Selector::parse("article, li").map_err(|_| anyhow!("选择器无效"))?;
    let track_sel = Selector::parse("a[data-track]").map_err(|_| anyhow!("选择器无效"))?;
    let time_sel = Selector::parse("time[datetime]").map_err(|_| anyhow!("选择器无效"))?;
    let title_sel = Selector::parse("span.text-pretty, h2").map_err(|_| anyhow!("选择器无效"))?;

    let mut seen = HashSet::new();
    let mut item_vec: Vec<(NaiveDate, Item)> = Vec::new();
    for card in doc.select(&card_sel) {
        let Some(track) = card.select(&track_sel).next() else {
            continue;
        };
        let Some(track_name) = track.value().attr("data-track") else {
            continue;
        };
        if !matches!(track_name, "news.featured" | "news.next" | "news.previous") {
            continue;
        }

        let Some(href) = track.value().attr("href") else {
            continue;
        };
        if !href.starts_with("/news/") {
            continue;
        }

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
            .build();
        item_vec.push((date, item));
    }

    item_vec.sort_by(|a, b| b.0.cmp(&a.0));
    item_vec.truncate(limit);

    let channel = ChannelBuilder::default()
        .title("SpaceX Super Intelligence News")
        .link(url)
        .description("SpaceX Super Intelligence 官方新闻")
        .items(
            item_vec
                .into_iter()
                .map(|(_, item)| item)
                .collect::<Vec<_>>(),
        )
        .build();
    Ok(channel.to_string())
}
