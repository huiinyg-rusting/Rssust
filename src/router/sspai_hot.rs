use crate::easyuser::*;
use anyhow::{Error, Result, anyhow};
use rss::*;
use serde_json::Value;
use std::collections::HashMap;

fn pick_i64(item: &Value, keys: &[&str]) -> Option<i64> {
    keys.iter()
        .find_map(|k| item.get(k).and_then(Value::as_i64))
}

fn render_item(item: &Value) -> Option<Item> {
    let title = item.get("title")?.as_str()?.trim();
    let id = item.get("id")?.as_i64()?;
    if title.is_empty() || id <= 0 {
        return None;
    }

    let link = format!("https://sspai.com/post/{}", id);
    let author = item
        .pointer("/author/nickname")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let summary = item.get("summary").and_then(Value::as_str).unwrap_or("");
    let banner = item.get("banner").and_then(Value::as_str).unwrap_or("");
    let like_count = pick_i64(item, &["like_count", "likes_count"]);
    let comment_count = pick_i64(item, &["comment_count", "comments_count"]);
    let pub_date = pick_i64(item, &["released_time", "released_at"]).map(timestamp_to_rss);

    let tags: Vec<String> = item
        .get("tags")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|t| {
                    t.get("title")
                        .or_else(|| t.get("name"))
                        .and_then(Value::as_str)
                })
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();

    let mut description = String::new();
    if !banner.is_empty() {
        // sspai CDN 在完全无 Referer 时返回 403，带任意 Referer 时返回 200；
        // 这里不加 referrerpolicy="no-referrer"，让阅读器带自身来源即可正常加载。
        description.push_str(&format!(
            "<img src=\"https://cdnfile.sspai.com/{}\" /><br>",
            escape_html(banner.trim_start_matches('/'))
        ));
    }
    if let Some(a) = &author {
        description.push_str(&format!("作者：{}<br>", escape_html(a)));
    }
    if let Some(likes) = like_count {
        description.push_str(&format!("点赞：{}  ", likes));
    }
    if let Some(comments) = comment_count {
        description.push_str(&format!("评论：{}", comments));
    }
    if like_count.is_some() || comment_count.is_some() {
        description.push_str("<br>");
    }
    if !tags.is_empty() {
        let tag_links: Vec<String> = tags
            .iter()
            .map(|t| {
                format!(
                    "<a href=\"https://sspai.com/tag/{}\">#{}</a>",
                    urlencoding::encode(t),
                    escape_html(t)
                )
            })
            .collect();
        description.push_str(&format!("{}<br>", tag_links.join(" ")));
    }
    if !summary.is_empty() {
        description.push_str(&escape_html(summary));
    }

    let mut builder = ItemBuilder::default();
    builder
        .title(Some(sanitize_xml_text(title)))
        .link(link)
        .description(sanitize_xml_text(&description));
    if let Some(a) = author {
        builder.author(Some(sanitize_xml_text(&a)));
    }
    if let Some(d) = pub_date {
        builder.pub_date(d);
    }
    Some(builder.build())
}

pub async fn get(para: HashMap<String, String>) -> Result<String, Error> {
    let tag = para
        .get("tag")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let limit = opt_usize(&para, "limit", 20).clamp(1, 50);
    let offset = opt_usize(&para, "offset", 0);

    let (url, list_key, channel_title, channel_link) = match &tag {
        Some(t) => (
            format!(
                "https://sspai.com/api/v1/articles?tag={}&limit={}&offset={}",
                urlencoding::encode(t),
                limit,
                offset
            ),
            "list",
            format!("少数派 · 标签「{}」最新文章", t),
            format!("https://sspai.com/tag/{}", urlencoding::encode(t)),
        ),
        None => (
            format!(
                "https://sspai.com/api/v1/article/hot/page/get?limit={}&offset={}",
                limit, offset
            ),
            "data",
            "少数派 · 热文榜".to_string(),
            "https://sspai.com/".to_string(),
        ),
    };

    let response = fetch_reqwest_get_with_headers(
        &url,
        &[("User-Agent", UA_CHROME), ("Referer", "https://sspai.com/")],
    )
    .await?;
    let json: Value = serde_json::from_str(&response)?;

    let arr = json
        .get(list_key)
        .and_then(Value::as_array)
        .ok_or_else(|| {
            anyhow!(
                "少数派接口未返回 {} 字段（可能触发风控或标签不存在）：{}",
                list_key,
                truncate(&response, 200)
            )
        })?;

    let item_vec: Vec<Item> = arr.iter().filter_map(render_item).collect();

    let channel = ChannelBuilder::default()
        .title(channel_title)
        .link(channel_link)
        .description("少数派热文榜/标签文章（官方 feed 仅提供最新文章，本路由提供热文与标签维度）")
        .items(item_vec)
        .build();
    Ok(channel.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_hot_schema() {
        let item = serde_json::json!({
            "id": 121840,
            "title": "用这些数据回顾这一年",
            "summary": "摘要 <测试>",
            "banner": "29/12/2026/article/a.jpeg",
            "released_time": 1798609874,
            "like_count": 88,
            "comment_count": 12,
            "author": {"nickname": "少数派编辑"},
            "tags": []
        });
        let it = render_item(&item).unwrap();
        assert_eq!(it.title(), Some("用这些数据回顾这一年"));
        assert_eq!(it.link(), Some("https://sspai.com/post/121840"));
        assert_eq!(it.author(), Some("少数派编辑"));
        assert!(it.pub_date().is_some());
        let d = it.description().unwrap();
        assert!(d.contains("https://cdnfile.sspai.com/29/12/2026/article/a.jpeg"));
        assert!(d.contains("&lt;测试&gt;"));
        assert!(!d.contains("referrerpolicy"));
    }

    #[test]
    fn renders_tag_schema() {
        let item = serde_json::json!({
            "id": 122041,
            "title": "AI 工具实践",
            "summary": "简介",
            "released_at": 1798692286,
            "likes_count": 10,
            "comments_count": 3,
            "tags": [{"title": "人工智能"}, {"name": "效率"}]
        });
        let it = render_item(&item).unwrap();
        let d = it.description().unwrap();
        assert!(d.contains("#人工智能") && d.contains("#效率"));
        assert!(d.contains("点赞：10"));
        assert!(d.contains("评论：3"));
        assert!(!d.contains("<img "));
    }

    #[test]
    fn rejects_item_without_id_or_title() {
        assert!(render_item(&serde_json::json!({"title": "无 id"})).is_none());
        assert!(render_item(&serde_json::json!({"id": 1, "title": "  "})).is_none());
    }
}
