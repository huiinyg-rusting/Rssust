# Router-name: sspai_hot  
**Commit time:** 2026.12.31  
**Cookies?:** no  
**Author:** AI编写  
**Introduction:** 少数派热文榜与标签最新文章；官方 `sspai.com/feed` 仅提供最新 10 篇文章，热文榜与标签维度无官方 RSS  
**Address:** rssust://sspai_hot  
**Example:** [rssust://sspai_hot](/sspai_hot)  
**robots.txt:** sspai.com 的 robots.txt 对 `User-agent: *` 无 Disallow 限制（仅对 Baiduspider 禁止部分路径），建议配置 `routes.rate_limit` 间隔不少于 300 秒  
**Parameter:**  
1. **tag**  
   Type of parameter: string  
   Default value: null  
   Meaning: 标签名（如 `AI`、`效率工具`），支持中文（会自动 URL 编码）；不填或为空时返回少数派热文榜，填写时返回该标签下的最新文章  
2. **limit**  
   Type of parameter: number  
   Default value: 20  
   Meaning: 拉取条数上限，范围 1-50（热文榜接口单次最多返回约 40 条，超出时按上游实际返回为准）  
3. **offset**  
   Type of parameter: number  
   Default value: 0  
   Meaning: 起始偏移量，用于跳过前 N 篇文章  

示例：热文榜 30 条 `rssust://sspai_hot?limit=30`；订阅 `AI` 标签 `rssust://sspai_hot?tag=AI`；跳过前 20 篇取下一页 `rssust://sspai_hot?offset=20`  

> 配图取自 `https://cdnfile.sspai.com/...`：该 CDN 在完全无 Referer 头时返回 403，因此条目内图片未添加 `referrerpolicy="no-referrer"`，由 RSS 阅读器默认带上自身来源即可正常加载。
**Environment Variables:** no
