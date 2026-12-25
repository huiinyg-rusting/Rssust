use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use chrono::NaiveDate;
use rss::*;
use scraper::{Html, Selector};
use std::collections::{HashMap, HashSet};

/* DeepSeek API 官方更新日志（Docusaurus SSG），无官方 RSS，robots.txt 允许。 */
const SITE: &str = "https://api-docs.deepseek.com";

fn iso_pubdate(date_str: &str) -> Option<(NaiveDate, String)> {
    let date = NaiveDate::parse_from_str(date_str.trim(), "%Y-%m-%d").ok()?;
    let rss = date.and_hms_opt(0, 0, 0)?.and_utc().to_rfc2822();
    Some((date, rss))
}

fn extract_date_id(id: &str) -> Option<String> {
    // date-2026-12-14 / 时间-2026-12-14
    let bytes = id.as_bytes();
    if bytes.len() < 10 {
        return None;
    }
    let tail = &id[id.len() - 10..];
    if NaiveDate::parse_from_str(tail, "%Y-%m-%d").is_ok() {
        Some(tail.to_string())
    } else {
        None
    }
}

fn clean_text(s: &str) -> String {
    s.split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .trim_end_matches('​') // Docusaurus 零宽空格锚点
        .trim()
        .to_string()
}

pub async fn get(para: HashMap<String, String>) -> Result<String, Error> {
    let lang = para.get("lang").map(|s| s.as_str()).unwrap_or("en");
    let (path, channel_title, channel_desc) = match lang {
        "zh" | "zh-cn" | "cn" => (
            "/zh-cn/updates/",
            "DeepSeek API 更新日志",
            "DeepSeek API 官方更新日志（中文）",
        ),
        _ => (
            "/updates/",
            "DeepSeek API Updates",
            "DeepSeek API official changelog",
        ),
    };
    let limit = opt_usize(&para, "limit", 20).min(100);
    let url = format!("{SITE}{path}");
    let html = fetch_reqwest_get_with_retry(&url, &[("User-Agent", UA_CHROME)]).await?;
    let doc = Html::parse_document(&html);

    // 页面主体是按日期 h2 分节，每节下有一个或多个 h3 更新项。
    let markdown_sel = Selector::parse(".theme-doc-markdown").map_err(|_| anyhow!("选择器无效"))?;
    let block_sel = Selector::parse("h2, h3, p, li, a").map_err(|_| anyhow!("选择器无效"))?;

    let root = doc
        .select(&markdown_sel)
        .next()
        .ok_or_else(|| anyhow!("未找到更新内容"))?;

    let mut seen = HashSet::new();
    let mut item_vec: Vec<(NaiveDate, Item)> = Vec::new();
    let mut current_date: Option<(NaiveDate, String)> = None;
    let mut current_h3_id: Option<String> = None;
    let mut current_title: Option<String> = None;
    let mut current_desc: Option<String> = None;
    let mut current_news_link: Option<String> = None;

    let flush = |item_vec: &mut Vec<(NaiveDate, Item)>,
                 seen: &mut HashSet<String>,
                 current_date: &Option<(NaiveDate, String)>,
                 current_h3_id: &Option<String>,
                 current_title: &Option<String>,
                 current_desc: &Option<String>,
                 current_news_link: &Option<String>,
                 url: &str| {
        let Some((date, pub_date)) = current_date.clone() else {
            return;
        };
        let Some(title) = current_title.clone() else {
            return;
        };
        let mut link = current_news_link
            .clone()
            .unwrap_or_else(|| match current_h3_id {
                Some(id) if !id.is_empty() => format!("{}#{}", url.trim_end_matches('/'), id),
                _ => url.to_string(),
            });
        if link.is_empty() {
            link = url.to_string();
        }
        if !seen.insert(link.clone()) {
            return;
        }
        let mut builder = ItemBuilder::default();
        builder
            .title(Some(sanitize_xml_text(&title)))
            .link(Some(link.clone()))
            .guid(Some(
                GuidBuilder::default().value(link).permalink(true).build(),
            ))
            .pub_date(Some(pub_date));
        if let Some(desc) = current_desc.clone().filter(|s| !s.is_empty()) {
            builder.description(Some(sanitize_xml_text(&desc)));
        }
        item_vec.push((date, builder.build()));
    };

    // 线性扫描 markdown 内的 h2/h3/p/a，按当前 h3 归集首段与 news 链接。
    for el in root.select(&block_sel) {
        let name = el.value().name();
        match name {
            "h2" => {
                flush(
                    &mut item_vec,
                    &mut seen,
                    &current_date,
                    &current_h3_id,
                    &current_title,
                    &current_desc,
                    &current_news_link,
                    &url,
                );
                current_h3_id = None;
                current_title = None;
                current_desc = None;
                current_news_link = None;
                let id = el.value().attr("id").unwrap_or("");
                current_date = extract_date_id(id).and_then(|d| iso_pubdate(&d));
            }
            "h3" => {
                flush(
                    &mut item_vec,
                    &mut seen,
                    &current_date,
                    &current_h3_id,
                    &current_title,
                    &current_desc,
                    &current_news_link,
                    &url,
                );
                current_h3_id = el.value().attr("id").map(|s| s.to_string());
                let title = clean_text(&el.text().collect::<String>());
                current_title = if title.is_empty() { None } else { Some(title) };
                current_desc = None;
                current_news_link = None;
            }
            "p" if current_title.is_some() && current_desc.is_none() => {
                // 只取当前 h3 下第一段非空正文作为摘要
                // 确认这个 p 属于当前 h3：线性扫描下成立（遇到下个 h3 会先 flush）
                let text = clean_text(&el.text().collect::<String>());
                if !text.is_empty() {
                    current_desc = Some(text);
                }
            }
            "a" if current_title.is_some() && current_news_link.is_none() => {
                if let Some(href) = el.value().attr("href") {
                    if href.contains("/news/") {
                        current_news_link = Some(resolve_url(href, &url));
                    }
                }
            }
            _ => {}
        }
    }
    flush(
        &mut item_vec,
        &mut seen,
        &current_date,
        &current_h3_id,
        &current_title,
        &current_desc,
        &current_news_link,
        &url,
    );

    if item_vec.is_empty() {
        return Err(anyhow!("没有抓取到任何更新"));
    }

    item_vec.sort_by(|a, b| b.0.cmp(&a.0));
    item_vec.truncate(limit);

    let channel = ChannelBuilder::default()
        .title(channel_title)
        .link(url)
        .description(channel_desc)
        .items(
            item_vec
                .into_iter()
                .map(|(_, item)| item)
                .collect::<Vec<_>>(),
        )
        .build();
    Ok(channel.to_string())
}
