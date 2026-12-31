### Routes provided by this server
### 本服务器所提供的路由清单
---
#### AP News
- [apnews_topics](../apnews_topics.md)
    AP News headlines by topic

#### AcFun
- [acfun_rank](../acfun_rank.md)
    AcFun 排行榜（日榜/三日榜/周榜），数据取自 AcFun 站内排行榜接口，无官方 RSS

#### BJNews (新京报)
- [bjnews_cat](../bjnews_cat.md)
    新京报分类文章

#### Baidu (百度热搜)
- [baidu_top](../baidu_top.md)
    百度热搜榜单（实时/科技/娱乐等分类），数据取自 top.baidu.com 页面内嵌 JSON，无官方 RSS

#### Bilibili
- [bilibili_audio_rank](../bilibili_audio_rank.md)
    B站音频榜单最新一期（热榜/原创榜）
- [bilibili_bangumi_follow](../bilibili_bangumi_follow.md)
    用户追番（追剧）列表，含总集数、最新一话与更新时间
- [bilibili_blackroom](../bilibili_blackroom.md)
    B站小黑屋封禁公示列表
- [bilibili_collection](../bilibili_collection.md)
    B站合集（合集，不是系列）视频列表，通过 season_id 获取合集内的视频
- [bilibili_dynamic](../bilibili_dynamic.md)
    获取指定 Bilibili 用户的动态（综合、视频、图文、直播、转发等），生成 RSS 源。入口函数 `pub async fn get(para: HashMap<String, String>) -> Result<String, Error>`，位于 `src/router/bilibili_dynamic.rs`。内部调用 Bilibili 官方 API `/x/polymer/web-dynamic/v1/feed/space`。
- [bilibili_fav](../bilibili_fav.md)
    bilibili UP主非默认收藏夹
- [bilibili_followers](../bilibili_followers.md)
    某 UP 主的粉丝列表
- [bilibili_link_news](../bilibili_link_news.md)
    bilibili 直播/小视频/相簿公告
- [bilibili_live_area](../bilibili_live_area.md)
    B站直播分区 (某分区下房间列表)
- [bilibili_partion](../bilibili_partion.md)
    bilibili 分区视频
- [bilibili_partion_ranking](../bilibili_partion_ranking.md)
    bilibili 分区视频排行榜
- [bilibili_popular](../bilibili_popular.md)
    B站热门视频
- [bilibili_precious](../bilibili_precious.md)
    B站入站必刷宝藏视频，从 api.bilibili.com/x/web-interface/popular/precious 获取。注意：此为 B 站官方精选的全站历史经典视频（非实时热门榜，内容偏老属正常）；实时热门请用 bilibili_popular
- [bilibili_search_hot](../bilibili_search_hot.md)
    B站热搜榜前10关键词
- [bilibili_series](../bilibili_series.md)
    B站系列（！！！只能系列，不能合集）视频列表，通过 series_id 获取系列中的视频
- [bilibili_splash](../bilibili_splash.md)
    B站APP端开屏广告信息（自动携带设备标识 buvid，无需登录）
- [bilibili_user_article](../bilibili_user_article.md)
    bilibili UP 主图文(专栏)
- [bilibili_user_coin](../bilibili_user_coin.md)
    bilibili UP 主投币视频
- [bilibili_user_fav](../bilibili_user_fav.md)
    bilibili UP 主默认收藏夹
- [bilibili_user_like](../bilibili_user_like.md)
    bilibili UP 主点赞视频
- [bilibili_video_page](../bilibili_video_page.md)
    bilibili 视频选集列表
- [bilibili_video_reply](../bilibili_video_reply.md)
    bilibili 视频评论
- [bilibili_vsearch](../bilibili_vsearch.md)
    bilibili 视频搜索
- [bilibili_weekly](../bilibili_weekly.md)
    Bilibili最新一期的每周精选

#### CENC (中国地震台网中心)
- [cenc_earthquake](../cenc_earthquake.md)
    中国地震台网中心 最新地震速报

#### Cailianpress (财联社)
- [cls_hot](../cls_hot.md)
    财联社热门文章排行榜

#### Caixin (财新网)
- [caixin_latest](../caixin_latest.md)
    财新网最新文章

#### Carnegie Endowment
- [carnegieendowment_news](../carnegieendowment_news.md)
    Carnegie Endowment for International Peace - International affairs think tank publications, events & videos (no official RSS)

#### Chinanews (中国新闻网)
- [chinanews](../chinanews.md)
    中国新闻网滚动新闻

#### DEV.to
- [devto_guides](../devto_guides.md)
    DEV.to Trending Guides (official RSS feed tag=guides)

#### DeepSeek
- [deepseek_updates](../deepseek_updates.md)
    DeepSeek API 官方更新日志，按网页日期块与更新项生成 RSS，无官方 RSS

#### Defense News
- [defensenews_news](../defensenews_news.md)
    Defense News - Global Defense & Military News (no official RSS, scraped)

#### Defense One
- [defenseone_news](../defenseone_news.md)
    Defense One - Defense & National Security News (no official RSS)

#### Discover Magazine
- [discovermagazine_news](../discovermagazine_news.md)
    Discover Magazine - Science News (no official RSS)

#### Douban
- [douban_book_latest](../douban_book_latest.md)
    豆瓣新书速递
- [douban_book_rank](../douban_book_rank.md)
    豆瓣热门图书排行
- [douban_event_hot](../douban_event_hot.md)
    豆瓣同城热门活动
- [douban_movie_classification](../douban_movie_classification.md)
    豆瓣电影分类
- [douban_movie_weekly](../douban_movie_weekly.md)
    豆瓣口碑榜（一周口碑电影、华语口碑剧集、国内口碑综艺），无官方 RSS，适合按周追踪高分影剧综

#### EEO (经济观察报)
- [eeo_kuaixun](../eeo_kuaixun.md)
    经济观察报快讯

#### Eastday (东方资讯)
- [eastday_24](../eastday_24.md)
    东方资讯24小时热闻

#### Eastmoney (东方财富)
- [eastmoney_kuaixun](../eastmoney_kuaixun.md)
    东方财富 7×24 全球财经快讯，支持栏目过滤与翻页（公开 JSON API，无官方 RSS）

#### Gelonghui (格隆汇)
- [gelonghui_home](../gelonghui_home.md)
    格隆汇首页，支持分类（推荐/股票/基金/新股/研报）

#### GitHub
- [github_advisor](../github_advisor.md)
    GitHub Advisory Database Security Advisories (REST API)
- [github_branch](../github_branch.md)
    GitHub 仓库分支列表
- [github_commits](../github_commits.md)
    GitHub repository recent commits on default branch via GraphQL API
- [github_contributors](../github_contributors.md)
    GitHub 仓库贡献者列表
- [github_discussions](../github_discussions.md)
    GitHub 仓库 Discussion 讨论列表 (GraphQL)
- [github_followers](../github_followers.md)
    GitHub user followers query via GraphQL API
- [github_gist](../github_gist.md)
    用户公开/私密 Gist 列表
- [github_issue](../github_issue.md)
    GitHub 仓库 Issue 列表
- [github_issue_comments](../github_issue_comments.md)
    GitHub repository recent Issue / Pull Request comments via GraphQL API
- [github_pull](../github_pull.md)
    GitHub 仓库 Pull Request 列表
- [github_release](../github_release.md)
    GitHub 仓库 Release 列表
- [github_repo_events](../github_repo_events.md)
    GitHub 仓库事件流 (push/issue/PR/release/star 等)
- [github_repo_stargazers](../github_repo_stargazers.md)
    GitHub 仓库加星用户时间线（含 Star 时间）
- [github_search](../github_search.md)
    GitHub 仓库搜索
- [github_starred](../github_starred.md)
    GitHub 用户收藏的仓库列表
- [github_stars](../github_stars.md)
    GitHub single repository star count via GraphQL API
- [github_tag](../github_tag.md)
    GitHub 仓库 Tag 列表
- [github_topic](../github_topic.md)
    GitHub Topics 话题下的仓库列表（抓取网页）
- [github_trending](../github_trending.md)
    GitHub Trending repositories (no official RSS, scraped)
- [github_user_events](../github_user_events.md)
    GitHub 用户最近公开动态（events）
- [github_user_repos](../github_user_repos.md)
    GitHub 用户的仓库列表

#### Glean
- [glean_blog](../glean_blog.md)
    Glean 官方博客列表，Webflow 服务端渲染直接提供标题、日期与摘要，无官方 RSS

#### Guancha (观察者网)
- [guancha_headline](../guancha_headline.md)
    观察者网头条

#### Guanhai (观海新闻)
- [guanhai](../guanhai.md)
    观海新闻首页推荐

#### Guokr (果壳网)
- [guokr_scientific](../guokr_scientific.md)
    果壳网 科学人 文章

#### Hacker News
- [hackernews](../hackernews.md)
    Hacker News Stories (official Algolia API)

#### Hume AI
- [hume_blog](../hume_blog.md)
    Hume AI 官方博客列表，服务端渲染提供标题与日期，无官方 RSS

#### IT之家
- [ithome_ranking](../ithome_ranking.md)
    IT之家热榜

#### Jianshu (简书)
- [jianshu_home](../jianshu_home.md)
    简书首页

#### Juejin (掘金)
- [juejin_pins](../juejin_pins.md)
    掘金沸点
- [juejin_trending](../juejin_trending.md)
    掘金热门文章

#### Kali Linux
- [kali_blog](../kali_blog.md)
    Kali Linux 官方博客（blog.kali.org 的更新，含发布日志与工具介绍）

#### LWN
- [lwn](../lwn.md)
    LWN.net（Linux 内核与技术新闻）官方 RSS 转接

#### Leiphone (雷锋网)
- [leiphone_newsflash](../leiphone_newsflash.md)
    雷锋网业界资讯

#### Liquid AI
- [liquid_news](../liquid_news.md)
    Liquid AI 官方新闻列表，服务端渲染直接提供标题与日期，无官方 RSS

#### LlamaIndex
- [llamaindex_blog](../llamaindex_blog.md)
    LlamaIndex 官方博客列表，列表页服务端渲染全部文章并带 ISO 日期，无官方 RSS

#### MIT Technology Review (麻省理工科技评论)
- [mittrchina](../mittrchina.md)
    MIT Technology Review 麻省理工科技评论中文站

#### MOE (教育部)
- [moe_news](../moe_news.md)
    教育部司局要闻列表（服务端渲染 HTML，无官方 RSS）

#### NASA
- [nasa_apod](../nasa_apod.md)
    NASA 每日天文一图（APOD），官方公开 API，无官方 RSS

#### NMC (中央气象台)
- [nmc_alarm](../nmc_alarm.md)
    中央气象台预警信号

#### NetEase
- [netease_today](../netease_today.md)
    网易新闻今日关注

#### OpenAI
- [openai_chatgpt_atlas_release](../openai_chatgpt_atlas_release.md)
    ChatGPT Atlas Release Notes (help.openai.com single page scrape)
- [openai_chatgpt_release](../openai_chatgpt_release.md)
    ChatGPT Release Notes (help.openai.com single page scrape)
- [openai_news](../openai_news.md)
    OpenAI Official News (rss.xml + full article content)
- [openai_research](../openai_research.md)
    OpenAI Research Articles (filtered from official RSS by category=Research)

#### Other
- [anthropic_news](../anthropic_news.md)
    Anthropic 官方新闻列表，页面服务端渲染直接提供标题、摘要与日期，无官方 RSS
- [cas_research](../cas_research.md)
    中国科学院科研进展列表（服务端渲染 HTML，无官方 RSS，robots.txt 不存在视为允许；pubDate 取链接文件名 tYYYYMMDD 中的发布日期）
- [cls_newsflash](../cls_newsflash.md)
    财联社实时电报快讯，支持频道过滤（全部/看盘/公告/基金要闻/港股/精选）
- [cognition_blog](../cognition_blog.md)
    Cognition 官方博客列表，页面服务端渲染直接提供标题、摘要与日期，无官方 RSS
- [cohere_blog](../cohere_blog.md)
    Cohere 官方博客列表，页面服务端渲染直接提供标题、摘要与日期，无官方 RSS
- [dongqiudi_news](../dongqiudi_news.md)
    懂球帝新闻
- [douyin_hot](../douyin_hot.md)
    抖音热搜榜，数据来自抖音网页端公开 JSON API；含热度值、上榜时间与话题封面图
- [epicgames_free](../epicgames_free.md)
    Epic 游戏商城限时免费游戏，当前可领的排在前面，并可选附带“即将免费”预告；数据来自 Epic 商店前端公开 JSON 接口
- [fireworks_blog](../fireworks_blog.md)
    Fireworks AI 官方博客列表，页面服务端渲染直接提供标题、摘要与日期，无官方 RSS
- [gamersky_news](../gamersky_news.md)
    游民星空（gamersky）游戏资讯列表（服务端渲染 HTML，无官方 RSS，robots.txt 仅禁 /indexbeta/）
- [gelonghui_newsflash](../gelonghui_newsflash.md)
    格隆汇实时快讯，支持频道（全部/最热/A股/港股/AI 等）
- [groq_blog](../groq_blog.md)
    Groq 官方博客与新闻列表，页面服务端渲染直接提供标题、日期与分类，无官方 RSS
- [jiemian_news](../jiemian_news.md)
    界面新闻（jiemian）要闻列表（服务端渲染 HTML，无官方 RSS，robots.txt 全允许）
- [lobsters_hot](../lobsters_hot.md)
    lobste.rs 热门/最新文章（via public JSON API: /hottest.json, /newest.json, /t/{tag}.json），含分数、评论数、标签与摘要
- [music163_toplist](../music163_toplist.md)
    网易云音乐排行榜
- [mydrivers_news](../mydrivers_news.md)
    快科技（mydrivers）今日资讯列表（服务端渲染 HTML，无官方 RSS，robots.txt 全允许）
- [nbd_news](../nbd_news.md)
    每经网（nbd）今日要闻列表（服务端渲染 HTML，无官方 RSS，robots.txt 全允许）
- [nga_forum](../nga_forum.md)
    NGA玩家社区分区帖子
- [qq_music_rank](../qq_music_rank.md)
    QQ 音乐排行榜，支持巅峰/地区/特色/全球四组榜单（热歌榜、飙升榜、新歌榜、流行指数榜、内地榜、欧美榜等），含排名、歌手、专辑与时长；数据来自网页端 musicu.fcg 公开接口
- [rust_blog](../rust_blog.md)
    The official Rust blog (blog.rust-lang.org) — latest posts scraped from the full post listing, with publish dates (US Eastern time)
- [steam_discounts](../steam_discounts.md)
    Steam 首页“特惠”区的打折游戏，含折扣率、原价/现价与折扣截止时间；数据来自 Steam 官方公开 JSON
- [steam_topsellers](../steam_topsellers.md)
    Steam 全球热销榜，含封面、当前价格与折扣信息；与 steam_discounts 同接口族（featuredcategories 的 top_sellers 区），数据来自 Steam 官方公开 JSON
- [weibo_hot_search](../weibo_hot_search.md)
    微博热搜榜，实时热搜前 50 条，含火热值与榜单标签，可直接订阅
- [zhibo8_news](../zhibo8_news.md)
    直播吧体育资讯，支持 NBA / 足球 / 电竞等栏目；自动去重并按链接取前 N 条，可选抓取详情页正文

#### PingWest (品玩)
- [pingwest_news](../pingwest_news.md)
    品玩 PingWest 首页精选资讯（无官方 RSS，抓取首页静态区块）

#### Rail12306 (中国铁路12306)
- [rail12306_news](../rail12306_news.md)
    12306 最新动态公告
- [rail12306_ticket](../rail12306_ticket.md)
    12306 火车票余票查询

#### STCN (证券时报网)
- [stcn_article_list](../stcn_article_list.md)
    证券时报网文章列表，按分类（要闻/股市/公司/基金/金融/评论/产经/科创板/新三板/ESG/滚动）
- [stcn_kx](../stcn_kx.md)
    证券时报网快讯
- [stcn_rank](../stcn_rank.md)
    证券时报网热榜（按分类）

#### Scientific American
- [scientificamerican_news](../scientificamerican_news.md)
    Scientific American - Science & Technology News (no official RSS)

#### Sina (新浪)
- [sina_finance](../sina_finance.md)
    新浪财经 7×24 直播快讯（公开 JSON API，无官方 RSS）

#### Smithsonian Magazine
- [smithsonianmag_news](../smithsonianmag_news.md)
    Smithsonian Magazine - Science, History & Culture (official RSS returns 403)

#### Solidot
- [solidot](../solidot.md)
    奇客的资讯，重要的东西

#### SpaceX Super Intelligence
- [spacexsi_news](../spacexsi_news.md)
    SpaceX Super Intelligence（x.ai/news 现 308 跳转至此）官方新闻列表，服务端渲染提供标题与日期，无官方 RSS

#### Sspai
- [sspai_hot](../sspai_hot.md)
    少数派热文榜与标签最新文章；官方 `sspai.com/feed` 仅提供最新 10 篇文章，热文榜与标签维度无官方 RSS

#### TMTpost (钛媒体)
- [tmtpost_new](../tmtpost_new.md)
    钛媒体最新文章

#### ThePaper
- [thepaper_featured](../thepaper_featured.md)
    澎湃新闻首页头条推荐

#### Toutiao (今日头条)
- [toutiao_hot](../toutiao_hot.md)
    今日头条热榜（公开 JSON API，无官方 RSS）

#### VideoCardz
- [videocardz_news](../videocardz_news.md)
    VideoCardz.com - Latest GPU & Hardware News (English tech site, no official RSS)

#### WallStreetCN
- [wallstreetcn_hot](../wallstreetcn_hot.md)
    华尔街见闻最热文章
- [wallstreetcn_kuaixun](../wallstreetcn_kuaixun.md)
    华尔街见闻 7×24 快讯流，支持频道过滤（公开 JSON API，无官方 RSS）

#### Yicai (第一财经)
- [yicai_headline](../yicai_headline.md)
    第一财经头条
- [yicai_latest](../yicai_latest.md)
    第一财经最新文章

#### Zhihu
- [zhihu_daily](../zhihu_daily.md)
    知乎日报（官方公开 API，无官方 RSS）
- [zhihu_hot](../zhihu_hot.md)
    知乎热榜

#### crates.io
- [crates_new](../crates_new.md)
    crates.io 最新发布的 Rust crate 聚合（官方公开 API，无官方 RSS）

#### iFeng (凤凰网)
- [ifeng_news](../ifeng_news.md)
    凤凰网资讯

