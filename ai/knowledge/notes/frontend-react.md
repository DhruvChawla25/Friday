---
note: frontend-react
topic: React and Next.js front ends
triggers: ["react", "next.js", "nextjs", "frontend", "front end", "web app", "component", "typescript", "vite", "tailwind"]
roadmap: Part 4, topics 246-262; Part 5, topics 265-288, 290-291
---
**Decide**
- Mostly content: static or server-rendered pages. Mostly interaction: client components where they are needed, not everywhere.
- Where each piece of state lives: URL for filters and tabs, server for saved data, component for the rest.

**Defaults**
- Follow the framework, router and styling the project already has. For a new one: TypeScript in strict mode.
- In the Next.js App Router, components run on the server by default; put "use client" on the smallest part that needs state, effects or browser APIs.
- Fetch on the server when possible; otherwise use one data library, not fetch calls scattered in effects.
- Design the loading, empty and error state of every view along with the full one.
- Compute values from props and state while rendering; keep effects for syncing with something outside React.

**Pitfalls**
- Anything imported by client code, and every `NEXT_PUBLIC_` or `VITE_` variable, is visible to visitors. No keys there.
- Server actions and API routes are public endpoints: check the user and the input inside each one.
- Hydration errors come from output that differs between server and browser: dates, random values, `window`.
- Array index as `key` breaks lists that reorder or delete.
- Double submits: disable the button while a request runs.

**Checks**
- Type check, lint and production build pass; the browser console is clean on every page.
- Reload on a deep link, use the back button, and try a slow or failed request.
