# PortFriendLio — Brand

> Status: v1 brand direction settled on 2026-12-01. **Lio v1 (an AI-generated exploration) is adopted as the reference**; the final asset still has to meet the requirements below.

## Personality

**A social app with a soul, and sober numbers.**
- The social side is warm, rounded and friendly: circles, Ideas, discussions, the mascot.
- Wherever money appears (weights, performance, suggested orders), the interface stays calm, precise and easy to read.
- Lio brings the warmth; the numbers stay out of his way.

## Mascot: Lio, the beaver

**Why a beaver?** A beaver builds its dam patiently, branch after branch, the way you build wealth over the long term. It also lives in a family colony, which echoes a circle of friends.

**How Lio gets made**: the founder will design Lio externally with an illustration tool, as a **soft, fluffy, "cloud-like" 2D character**. The final design must meet these requirements:

- **Unmistakably a beaver, never a bear or a hamster**:
  - a wide, flat paddle tail with a crosshatch texture;
  - two big **orange** front teeth;
  - small, round, low-set ears;
  - a rounded snout with whiskers.
- **Plush, cloud-like, rounded silhouette** that feels comforting.
- **Caramel fur with a cream belly** (e.g. `#C98B5A` / `#F3DFC6`). River-blue accents are allowed, but no green and no red (rule B2).
- **Delivered as a vector (SVG)**, legible as an app icon at **24 px**, and working on both **light and dark** backgrounds.
- **A licence that allows commercial use.**
- **Distinct from well-known French beaver characters**, such as the Père Castor children's books and the Castors Juniors.

**Lio v1 reference (adopted 2026-12-01).** An AI-generated exploration nails the personality and silhouette: plush and cloud-like, a rebellious tuft, big shiny eyes, a scaled paddle tail, poses for waving and for sleeping curled on his tail, and a river-and-dam setting. Before it becomes the final asset, it needs these fixes:
- [ ] Two orange front teeth visible, even when he smiles.
- [ ] Smaller ears, set lower on the sides of the head (today they read slightly bear-like).
- [ ] Scarf in river blue `#1F5F9E` instead of green (rule B2).
- [ ] A flat 2D vector version (solid fills, no fur strands) for the app icon at 24 px and for SVG export.
- [ ] The final artwork redrawn by an illustrator: purely AI-generated images are weakly protected by copyright, and a human redraw makes Lio truly ours.

Until then, the app uses a simple placeholder icon. The tagline stays "Ensemble, on construit mieux"; "on investit mieux" is avoided because it implies better returns.

**Deferred**: behaviour rules (where Lio appears, what he reacts to) will be decided later.

## Colour tokens: "wood & river"

River blue carries trust and is the primary colour. Wood and caramel carry warmth. Contrast ratios follow WCAG; body text needs at least 4.5:1.

### Light mode

| Token | Hex | Use | Contrast |
|---|---|---|---|
| `river-700` | `#1F5F9E` | Primary: buttons, links | 6.1:1 on cream |
| `river-100` | `#E3EEF8` | Tinted backgrounds, selection | — |
| `wood-700` | `#8B5A3C` | "Friend" in the wordmark, text accents | 5.4:1 on cream |
| `wood-500` | `#C98B5A` | Lio's fur, illustrations, **never text** | — |
| `cream-50` | `#FBF6EE` | Page background | — |
| `paper` | `#FFFDF9` | Cards | — |
| `ink-900` | `#172234` | Text | 14.9:1 on cream |
| `ink-600` | `#4A5568` | Secondary text | 7.0:1 on cream |
| `gain` | `#177A43` | Performance up only | 5.3:1 on paper |
| `loss` | `#C0392B` | Performance down only | 5.3:1 on paper |

### Dark mode

| Token | Hex | Use | Contrast |
|---|---|---|---|
| `night-900` | `#0E1726` | Page background | — |
| `night-800` | `#162236` | Cards | — |
| `river-300` | `#7DB3E8` | Primary | 8.1:1 on night-900 |
| `wood-300` | `#E0B48A` | "Friend", accents | 9.4:1 on night-900 |
| `text` | `#EAF0F7` | Text | 15.6:1 on night-900 |
| `text-muted` | `#A9B6C8` | Secondary text | 8.7:1 on night-900 |
| `gain` | `#4CC38A` | Performance up only | 7.2:1 on night-800 |
| `loss` | `#F07A6E` | Performance down only | 5.9:1 on night-800 |

The theme follows the device setting by default, with a manual toggle.

## Rule B2: green and red mean performance, nothing else

- Green and red are **reserved for gains and losses**. Brand colours are never green or red, so a green element is never ambiguous. The same goes for illustrations, including the mascot.
- **Never colour alone**: every gain or loss shows an arrow and a sign, e.g. `▲ +6.4 %` and `▼ −2.3 %`. About 8 % of men can't reliably tell red from green.

## Typography

| Font | Role | Notes |
|---|---|---|
| **Fredoka** (400–700) | Headings, Lio's speech bubbles, empty states | Rounded like the plush. **Never for numbers.** |
| **Inter** (400–700) | Interface text and every number | `font-variant-numeric: tabular-nums` so percentage columns line up |

Fonts are **self-hosted**, not loaded from a third-party font CDN at runtime. That keeps visitors' IP addresses away from third parties, for GDPR.

## App icon and wordmark

- **App icon**: Lio's head on a rounded square. Light tile is `river-700` (or `cream-50`/`paper` if the final design needs more contrast); dark tile is `night-900`. Legibility is checked at 64, 40 and 24 px.
- **Wordmark**: **Port**Friend**Lio**, set in Fredoka 600, written as one word with capital P, F and L.

  | Part | Light mode | Dark mode |
  |---|---|---|
  | "Port" and "Lio" | ink `#172234` | `#EAF0F7` |
  | "Friend" | `wood-700` `#8B5A3C` | `wood-300` `#E0B48A` |

  Lio's head can sit to the left of the wordmark.
