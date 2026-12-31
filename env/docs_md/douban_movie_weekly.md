# Router-name: douban_movie_weekly  
**Commit time:** 2026.12.31  
**Cookies?:** no  
**Author:** AI编写  
**Introduction:** 豆瓣口碑榜（一周口碑电影、华语口碑剧集、国内口碑综艺），无官方 RSS，适合按周追踪高分影剧综  
**Address:** rssust://douban_movie_weekly  
**Example:** [rssust://douban_movie_weekly](/douban_movie_weekly)  
**robots.txt:** m.douban.com 的 robots.txt 未禁止 `/rexxar/api/v2/subject_collection` 路径（仅禁止 notification_chart/market），建议配置 `routes.rate_limit` 间隔不少于 3600 秒  
**Parameter:**  
1. **type**  
   Type of parameter: string  
   Default value: movie  
   Meaning: 榜单类型，movie=一周口碑电影榜（每周五更新），tv=华语口碑剧集榜（每周三更新），show=国内口碑综艺榜（每周一更新）；其他值会报错  
2. **count**  
   Type of parameter: number  
   Default value: 10  
   Meaning: 拉取条数上限，范围 1-50（榜单本身通常只有 10 条，超出总数时按实际返回条数为准）  

示例：订阅华语口碑剧集 `rssust://douban_movie_weekly?type=tv`；订阅国内口碑综艺 `rssust://douban_movie_weekly?type=show`  

> 与 `douban_movie_classification`（按标签/排序搜索影片）不同，本路由是豆瓣官方口碑周榜；豆瓣月度电影口碑榜无对应 `subject_collection` 接口（`movie_monthly_best` 返回 404），因此未提供月榜参数。
**Environment Variables:** no
