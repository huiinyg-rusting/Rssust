# Router-name: liquid_news  
**Commit time:** 2026.12.14  
**Cookies?:** no  
**Author:** AI编写 / huiinyg审核  
**Introduction:** Liquid AI 官方新闻列表，服务端渲染直接提供标题与日期，无官方 RSS  
**Address:** rssust://liquid_news  
**Example:** [rssust://liquid_news](/liquid_news)  
**robots.txt:** www.liquid.ai 的 robots.txt 为 User-Agent: * / Allow: /，仅禁止 /admin 与 /api/，未禁止 /news；建议限流 600s  
**Parameter:**  
   可选 limit：返回条数，默认 20，最大 100  
**Environment Variables:** no