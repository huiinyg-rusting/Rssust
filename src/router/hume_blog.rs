use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use chrono::NaiveDate;
use rss::*;
use scraper::{Html, Selector};
use std::collections::{HashMap, HashSet};

/* Hume AI 官方博客列表：SSR 完整、无官方 RSS，robots.txt 未禁止 /blog */
const SITE: &str = "https://www.hume.ai";

fn iso_pubdate(date_str: &str) -> Option<(NaiveDate, String)> {
    let date = date_str
        .get(..10)
        .and_then(|s| NaiveDate::parse_from_str(s, "%Y-%m-%d").ok())?;
    let rss = date.and_hms_opt(0, 0, 0)?.and_utc().to_rfc2822();
    Some((date, rss))
}

pub async fn get(para: HashMap<String, String>) -> Result<String, Error> {
    let limit = opt_usize(&para, "limit", 20).min(100);
    let url = format!("{SITE}/blog");
    let html = fetch_reqwest_get_with_retry(&url, &[("User-Agent", UA_CHROME)]).await?;
    let doc = Html::parse_document(&html);

    // 首页头条用 <article> + <h2>（time 是链接的兄弟节点），
    // 下方列表用普通 <a> + <h3>（time 在链接内），统一按“容器”抓取。
    let container_sel =
        Selector::parse("article, a[href^=\"/blog/\"]").map_err(|_| anyhow!("选择器无效"))?;
    let link_sel = Selector::parse("a[href^=\"/blog/\"]").map_err(|_| anyhow!("选择器无效"))?;
    let title_sel = Selector::parse("h2, h3").map_err(|_| anyhow!("选择器无效"))?;
    let date_sel = Selector::parse("time[datetime]").map_err(|_| anyhow!("选择器无效"))?;

    let mut seen = HashSet::new();
    let mut item_vec: Vec<(NaiveDate, Item)> = Vec::new();
    for container in doc.select(&container_sel) {
        let href = container
            .value()
            .attr("href")
            .filter(|href| href.starts_with("/blog/"))
            .or_else(|| {
                container
                    .select(&link_sel)
                    .find(|el| {
                        el.value()
                            .attr("href")
                            .is_some_and(|href| !href.starts_with("/blog/author/"))
                    })
                    .and_then(|el| el.value().attr("href"))
            });
        let Some(href) = href else {
            continue;
        };
        // 作者/分类页不是文章，跳过
        if href.starts_with("/blog/author/") || href.starts_with("/blog/category/") {
            continue;
        }

        let Some(title) = container
            .select(&title_sel)
            .next()
            .map(|el| el.text().collect::<String>().trim().to_string())
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let Some(date_str) = container
            .select(&date_sel)
            .next()
            .and_then(|el| el.value().attr("datetime"))
        else {
            continue;
        };
        let Some((date, pub_date)) = iso_pubdate(date_str) else {
            continue;
        };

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

    if item_vec.is_empty() {
        return Err(anyhow!("没有抓取到任何文章"));
    }

    item_vec.sort_by(|a, b| b.0.cmp(&a.0));
    item_vec.truncate(limit);

    let channel = ChannelBuilder::default()
        .title("Hume AI Blog")
        .link(url)
        .description("Hume AI 官方博客")
        .items(
            item_vec
                .into_iter()
                .map(|(_, item)| item)
                .collect::<Vec<_>>(),
        )
        .build();
    Ok(channel.to_string())
}
