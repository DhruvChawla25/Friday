---
note: ui-accessibility
topic: Responsive, accessible pages
triggers: ["responsive", "accessibility", "accessible", "css", "layout", "contact form", "dark mode", "keyboard navigation", "screen reader", "wcag"]
roadmap: Part 4, topics 211-212, 218-229, 245; Part 5, topics 278, 292; Part 18, topic 804
---
**Decide**
- The one thing a visitor should do on each page; give it the clearest place.
- Colour, spacing and type scales as CSS variables or theme tokens before styling pages.

**Defaults**
- Start at phone width and add breakpoints where the layout breaks, not per device.
- Grid for page structure, flexbox for rows of items, `rem` for type, `max-width` on long text.
- Real elements first: `button` for actions, `a` for links, `label` for every field, one `h1`, headings in order. ARIA only when no element fits.
- Dark mode by swapping tokens; follow `prefers-color-scheme` and let the user override it.
- Forms: correct `type` and `autocomplete`, the error next to its field and linked to it, and typed values kept after an error.

**Pitfalls**
- Placeholder text used as the label.
- Removing the focus outline without a visible replacement.
- Meaning shown by colour alone.
- Dialogs that do not take focus, close with Escape and return focus.
- Movement that ignores `prefers-reduced-motion`.

**Checks**
- No sideways scroll at 360 px or at 200% zoom; long names and empty lists still look right.
- The main task works with the keyboard only, with focus always visible.
- Text contrast at least 4.5:1 (3:1 for large text) in light and dark.
- An automated check such as axe or Lighthouse, then a manual pass: tools find only part of the problems.
