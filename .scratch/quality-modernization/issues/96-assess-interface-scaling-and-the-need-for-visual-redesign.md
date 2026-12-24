# 96: Assess interface scaling and the need for visual redesign

**What to build:** Decide whether targeted readability changes or a broader redesign are justified by actual screens.

**Phase:** 9 — Product verification and deferred decisions  
**Model:** M — Sonnet or equivalent  
**Type:** Investigation only  
**Status:** done

**Blocked by:** [95: Describe repeatable UI verification scenes](95-describe-repeatable-ui-verification-scenes.md)

## Scope

Prepare a comparison using the current design tokens, minimum window, default and larger OS scales where supported. Use gate evidence and request missing captures at 99. Do not change tokens or add a scaling setting.

## Acceptance criteria

- [ ] Compare Hero overlays on bright art, metadata, settings labels, slider controls and long localized titles. Distinguish demonstrated defects from risks.
- [ ] Give separate recommendations for scaling and visual redesign with evidence, priority and smallest useful trial. Retain the current system absent evidence.

## Handoff

Record the deliverable below, including constraints, unavailable evidence and a recommendation or decision rule. No product code, dependency changes or standalone test runs. [99: Decide release readiness across supported platforms](99-decide-release-readiness-across-supported-platforms.md) owns execution and any measurements.

## Findings

No screen was viewed for this: earlier captures are gone and none cover Phases 6–8.

**Calculated risk, Hero text on bright art.** WCAG contrast over a pure white backdrop, from the two scrim gradients and the slide geometry:

| Text (needed) | Left edge | 300 px in, 800 px window | 300 px in, 1200 px window |
| --- | --- | --- | --- |
| Title (3) | 7.2 | 1.5 | 2.5 |
| Facts line (4.5) | 8.7 | 2.1 | 3.4 |
| Overview (4.5) | 6.6 | 2.2 | 3.2 |

The text column is up to 594 px wide, 88% of the slide at the minimum window, but the side scrim ends at 60% of it. This is a worst case by calculation, not an observed defect; typical art is darker, and a title logo may replace the title.

**Other risks, not quantified:** 11 px meta text on low-density displays; cut-off localized titles (there is a reveal, unseen). The app follows the OS scale factor and has no scaling setting.

**Recommendations**
- **Scaling:** no change and no setting. Trial: the 95 scenes at the minimum window and one larger OS scale. Low priority.
- **Redesign:** not justified by any evidence. Keep the system.
- **Smallest trial (medium priority):** view a white backdrop in the Hero; if confirmed, carry the side scrim across the text column. That is a component change, not a token change.
