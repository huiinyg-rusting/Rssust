use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use rss::*;
use serde_json::Value;
use std::collections::HashMap;

/// 豆瓣口碑榜（无官方 RSS）：映射到已实测可用的 subject_collection 榜单 ID。
/// 返回 `(collection_id, 榜单名, 更新时间说明)`。
fn collection_for_type(kind: &str) -> Result<(&'static str, &'static str, &'static str), Error> {
    match kind {
        "" | "movie" => Ok(("movie_weekly_best", "一周口碑电影榜", "每周五更新")),
        "tv" => Ok(("tv_chinese_best_weekly", "华语口碑剧集榜", "每周三更新")),
        "show" => Ok(("show_chinese_best_weekly", "国内口碑综艺榜", "每周一更新")),
        _ => Err(anyhow!(
            "不支持的 type 参数: {:?}，可选 movie(一周口碑电影)、tv(华语口碑剧集)、show(国内口碑综艺)",
            kind
        )),
    }
}

fn build_item(item: &Value, fallback_rank: usize) -> Option<Item> {
    let title = item.get("title")?.as_str()?.trim();
    if title.is_empty() {
        return None;
    }
    let link = item
        .get("url")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    let rank = item
        .get("rank")
        .and_then(Value::as_i64)
        .unwrap_or(fallback_rank as i64);
    let subtitle = item
        .get("card_subtitle")
        .and_then(Value::as_str)
        .unwrap_or("");
    let summary = item
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or("");
    let comment = item.get("comment").and_then(Value::as_str).unwrap_or("");
    let cover = item
        .get("cover_url")
        .and_then(Value::as_str)
        .or_else(|| item.pointer("/pic/large").and_then(Value::as_str))
        .or_else(|| item.pointer("/pic/normal").and_then(Value::as_str))
        .unwrap_or("");

    let rating_text = match item.pointer("/rating/value").and_then(Value::as_f64) {
        Some(v) if v > 0.0 => {
            let count = item
                .pointer("/rating/count")
                .and_then(Value::as_i64)
                .unwrap_or(0);
            format!("{:.1}（{} 人评价）", v, count)
        }
        _ => item
            .get("null_rating_reason")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .unwrap_or("暂无评分")
            .to_string(),
    };

    let mut description = String::new();
    if !cover.is_empty() {
        description.push_str(&format!(
            "<img src=\"{}\" referrerpolicy=\"no-referrer\"><br>",
            escape_html(cover)
        ));
    }
    description.push_str(&format!(
        "No.{}<br>评分：{}",
        rank,
        escape_html(&rating_text)
    ));
    if !subtitle.is_empty() {
        description.push_str(&format!("<br>信息：{}", escape_html(subtitle)));
    }
    if !summary.is_empty() {
        description.push_str(&format!("<br>简介：{}", escape_html(summary)));
    }
    if !comment.is_empty() {
        description.push_str(&format!("<br>短评：{}", escape_html(comment)));
    }

    Some(
        ItemBuilder::default()
            .title(Some(sanitize_xml_text(&format!("#{} {}", rank, title))))
            .link(link)
            .description(sanitize_xml_text(&description))
            .build(),
    )
}

pub async fn get(para: HashMap<String, String>) -> Result<String, Error> {
    let kind = para
        .get("type")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .unwrap_or("movie");
    let (collection_id, chart_name, update_note) = collection_for_type(kind)?;
    let count = opt_usize(&para, "count", 10).clamp(1, 50);

    let url = format!(
        "https://m.douban.com/rexxar/api/v2/subject_collection/{}/items?start=0&count={}",
        collection_id, count
    );
    let referer = format!("https://m.douban.com/subject_collection/{}", collection_id);

    let response = fetch_reqwest_get_with_headers(
        &url,
        &[("Referer", referer.as_str()), ("User-Agent", UA_CHROME)],
    )
    .await?;
    let json: Value = serde_json::from_str(&response)?;

    let items = json
        .get("subject_collection_items")
        .and_then(Value::as_array)
        .ok_or_else(|| {
            anyhow!(
                "豆瓣口碑榜接口未返回 subject_collection_items（可能触发风控或榜单已下线）：{}",
                truncate(&response, 200)
            )
        })?;

    let item_vec: Vec<Item> = items
        .iter()
        .enumerate()
        .filter_map(|(idx, item)| build_item(item, idx + 1))
        .collect();

    let link = format!("https://m.douban.com/subject_collection/{}", collection_id);
    let channel = ChannelBuilder::default()
        .title(format!("豆瓣 · {}", chart_name))
        .link(link)
        .description(format!(
            "豆瓣{}（{}），来自 m.douban.com 榜单接口",
            chart_name, update_note
        ))
        .items(item_vec)
        .build();
    Ok(channel.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_supported_types() {
        assert_eq!(collection_for_type("").unwrap().0, "movie_weekly_best");
        assert_eq!(collection_for_type("movie").unwrap().0, "movie_weekly_best");
        assert_eq!(
            collection_for_type("tv").unwrap().0,
            "tv_chinese_best_weekly"
        );
        assert_eq!(
            collection_for_type("show").unwrap().0,
            "show_chinese_best_weekly"
        );
        assert!(collection_for_type("monthly").is_err());
    }

    #[test]
    fn builds_item_and_escapes_html() {
        let item = serde_json::json!({
            "title": "测试 <片> & 名",
            "url": "https://movie.douban.com/subject/123/",
            "rank": 1,
            "card_subtitle": "2026 / 剧情",
            "description": "简介 <b>粗体</b>",
            "comment": "不错 \"好\"",
            "cover_url": "https://img.example.com/a.jpg",
            "rating": {"value": 8.4, "count": 1234}
        });
        let built = build_item(&item, 1).unwrap();
        assert_eq!(built.title(), Some("#1 测试 <片> & 名"));
        let desc = built.description().unwrap_or("");
        assert!(desc.contains("&lt;b&gt;粗体&lt;/b&gt;"));
        assert!(desc.contains("8.4（1234 人评价）"));
        assert!(desc.contains("<img src=\"https://img.example.com/a.jpg\""));
    }
}
