# 58: Retry failed Series or Episode loads

**What to build:** A failed Series page can recover without leaving and reopening it.

**Phase:** 5 — Home, Library and Series recovery  
**Model:** S — Luna / Haiku  
**Type:** Implementation  
**Status:** done

**Blocked by:** [45: Verify navigation and search restoration](45-verify-navigation-and-search-restoration.md)

## Scope

Route Retry to initial Series loading or the selected season as appropriate. Keep mutation errors distinct from load failures.

## Acceptance criteria

- [ ] Failed initial loading and failed season loading each expose the correct Retry action.
- [ ] A successful retry clears that load error, retains the chosen season and does not repeat watched or favorite changes.

## Handoff

Read the [working agreement](../PLAN.md#working-agreement) and only the relevant callers. Make this slice only. Hand off the changed behavior and any uncertainty to [59: Verify progressive browsing and recovery](59-verify-progressive-browsing-and-recovery.md). Do not run a build, test suite, lint or screenshot pass for this ticket.

### Implementation

Load errors show a Retry that reloads the Series or the selected season; watched and favorite errors stay a separate inline line with no Retry. Behavior is for gate 59 to verify.
