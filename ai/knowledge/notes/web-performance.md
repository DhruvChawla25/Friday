---
note: web-performance
topic: Making pages and apps faster
triggers: ["slow", "performance", "faster", "speed up", "page speed", "lighthouse", "core web vitals", "caching", "optimise", "optimize", "bundle size"]
roadmap: Part 5, topics 288, 293; Part 6, topic 340; Part 8, topic 401; Part 18, topic 802
---
**Decide**
- What is slow for whom, with a number: first load, a click, one endpoint. Set a target and stop when it is met.
- Where the time goes: server, network, download size or browser work. Measure before changing anything.

**Defaults**
- Measure the production build, not the development server, with a throttled phone profile.
- Core Web Vitals, "good" values: main content shown (LCP) within 2.5 s, response to input (INP) within 200 ms, layout shift (CLS) at most 0.1.
- Images are the usual cause: right size, modern format, width and height set, lazy loading below the fold but not for the main image.
- Send less JavaScript: remove unused packages, load heavy parts on demand.
- Files with a hash in the name: cache for a year. HTML: recheck each time.
- Server: fix the slow query, then run independent calls in parallel, then cache.

**Pitfalls**
- A cache without a plan for old data adds bugs. Decide the key, the lifetime and what clears it.
- Never put one user's page or API answer in a shared cache.
- Fonts and banners that arrive late move the page: reserve their space.
- Averages hide the slow cases; look at the slowest 5%.
- Memoising everything in React adds work; profile first.
- One Lighthouse run is noisy: take the middle of several.

**Checks**
- The same measurement before and after, same conditions, both numbers in the report.
- Features still work, and a changed item shows up when it should.
