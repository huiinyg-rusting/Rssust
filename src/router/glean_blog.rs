use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use chrono::NaiveDate;
use regex::Regex;
use rss::*;
use scraper::{Html, Selector};
use std::collections::{HashMap, HashSet};

/* Glean 官方博客列表：Webflow 服务端渲染完整，无官方 RSS，robots.txt 未禁止 /blog */
const SITE: &str = "https://www.glean.com";

fn glean_pubdate(date_str: &str) -> Option<(NaiveDate, String)> {
    let date = NaiveDate::parse_from_str(date_str.trim(), "%B %d, %Y").ok()?;
    let rss = date.and_hms_opt(0, 0, 0)?.and_utc().to_rfc2822();
    Some((date, rss))
}

pub async fn get(para: HashMap<String, String>) -> Result<String, Error> {
    let limit = opt_usize(&para, "limit", 20).min(100);
    let url = format!("{SITE}/blog");
    let html = fetch_reqwest_get_with_retry(&url, &[("User-Agent", UA_CHROME)]).await?;
    let doc = Html::parse_document(&html);

    let card_sel = Selector::parse(r#"div[role="listitem"]"#).map_err(|_| anyhow!("选择器无效"))?;
    let link_sel = Selector::parse(r#"a[href^="/blog/"]"#).map_err(|_| anyhow!("选择器无效"))?;
    let title_sel = Selector::parse("h2, h3").map_err(|_| anyhow!("选择器无效"))?;
    let desc_sel =
        Selector::parse(r#"p[fs-list-field="subheading"], div.blognew-featured-card_subtext"#)
            .map_err(|_| anyhow!("选择器无效"))?;
    let date_re = Regex::new(
        r"(January|February|March|April|May|June|July|August|September|October|November|December)\s+\d{1,2},\s*\d{4}",
    )
    .map_err(|_| anyhow!("日期正则无效"))?;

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

        // 普通卡片日期在 div.blognew_card-date，置顶卡片在通用文本节点中，统一用日期正则提取
        let text = card.text().collect::<Vec<_>>().join(" ");
        let Some(date_match) = date_re.find(&text) else {
            continue;
        };
        let Some((date, pub_date)) = glean_pubdate(date_match.as_str()) else {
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

        let description = card
            .select(&desc_sel)
            .next()
            .map(|elem| elem.text().collect::<String>().trim().to_string())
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

    // 置顶文章与网格混排，按发布时间倒序保证 feed 顺序稳定
    item_vec.sort_by(|a, b| b.0.cmp(&a.0));
    item_vec.truncate(limit);

    let channel = ChannelBuilder::default()
        .title("Glean Blog")
        .link(url)
        .description("Glean 官方博客")
        .items(
            item_vec
                .into_iter()
                .map(|(_, item)| item)
                .collect::<Vec<_>>(),
        )
        .build();
    Ok(channel.to_string())
}
