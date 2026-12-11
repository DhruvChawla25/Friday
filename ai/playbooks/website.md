---
playbook: website
version: 1
triggers: ["website", "site", "landing page", "web app", "portfolio", "वेबसाइट"]
default_agent: claude-code
fallback_agents: [opencode, qwen-code]
needs_approval: [deploy, buy_domain, paid_service]
fields:
  name: Name of the business or project → Your Business
  kind: What kind of business or project → a local business
  pages: Must-have pages → Home, Menu/Services, About, Contact
  colors: Brand colours or logo → a tasteful palette that fits the business
---

# Playbook: build a website

## 1. Ask once (only if unknown; otherwise use the default and say so)
- Name of the business or project → default: a placeholder the user can change
- Must-have pages → default: Home, Menu/Services, About, Contact
- Brand colours or logo → default: a tasteful palette that fits the business
- Where to deploy → default: **local preview only**; deploy waits for the user's command

## 2. Brief sent to the agent
Build a production-quality website for **{{name}}** ({{kind}}).

**Pages:** {{pages}}. Each page has real, specific copy (no lorem ipsum).
**Stack:** Next.js (App Router) + TypeScript + Tailwind CSS, unless the project memory says otherwise.
**Design:** mobile-first, responsive at 360 / 768 / 1280 px, consistent spacing scale, readable type, the brand palette {{colors}}, light and dark mode.
**Accessibility:** WCAG 2.2 AA: semantic HTML, alt text, focus states, colour contrast ≥ 4.5:1, works with the keyboard only.
**SEO:** title and meta description per page, OpenGraph image, sitemap.xml, robots.txt, structured data (LocalBusiness when relevant).
**Performance:** Lighthouse ≥ 90 in every category; optimised images (`next/image`), no layout shift.
**Business features when they fit:** map + opening hours, menu/prices from one data file, contact form (no backend secrets in the client).
**Security:** no secrets in the repo; environment variables documented in `.env.example`; security headers.

**Done means:**
1. `npm run build` passes with no errors or warnings.
2. A screenshot of every page at phone and desktop width.
3. A README: how to run it, where to edit content, how to deploy.
4. A short report: what was built, what defaults were used, what needs the user.

## 3. Deploy (only after the user says so)
- **Local (Arch laptop over Tailscale):** Dockerfile + `docker compose`, served behind Caddy, reachable at the laptop's Tailscale name.
- **Vercel / Cloudflare Pages:** only with a token the user put in Friday's vault. Never ask for the token in chat.
- After deploying: open the URL, check every page loads, report the link.
