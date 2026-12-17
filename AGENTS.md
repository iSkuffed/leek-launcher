# Project Rules

These rules apply to all UI text, settings, and behavior in LarpLauncher.

## 1. Plain Language

- Write words in full. No leet speak (no "L33T", "Pr3ss", etc.).
- Use "Error", not "Err".
- Use "On" / "Off" or "Yes" / "No" for toggles and choices. Never "1" / "0".
- Spell out names in full: "English", not "En". No shorthand codes.

## 2. One Setting, One Place

- Every setting lives in exactly one place, grouped by category.
- Settings are not duplicated across screens. A setting that appears in two places is a bug.
- Launch Options holds launch arguments only. Game settings go in their category.
- Setting names are real words, not mode codes. "DLSS Mode" with values such as "Quality" or "Performance", not "E" or "M".
- Example: DLSS belongs under Game Settings > Video, not Launch Options.

## 3. Nothing Unexplained

- Every label, status, and marker has an explanation the user can read.
- Labels such as "Untested" must say what they mean. "Untested: this option has not been verified on this build and may not work."
- Every marker or colored dot (including pink dots) has a tooltip or legend that says what it means.

## 4. Centered Sliders

- A slider that runs from negative to positive has 0 at the center of the bar.
- Example: a bar from -2.0 to +2.0 has 0.0 in the middle. Fill grows left for negative values and right for positive values.
- An empty bar is never used to mean 0.

## 5. No "Default" as a Value

- Never display "Default" as a value.
- Always show the actual value.
- Where a value was set by default, show the default number or option next to it, so the user can set it back. Example: "Render Scale: 1.0 (default 1.0)".
- Provide a reset action for any setting that has a default.

## 6. Hide Dependent Options

- When a parent option is disabled, its sub-options are hidden.
- Example: Motion Blur set to Off hides Motion Blur Limit and Motion Blur Scale.

## 7. Title Case

- Capitalize the first letter of every word in titles, labels, and headings.
- Examples: "Render Scale", "Texture Detail".
- Acronyms stay uppercase: "DLSS", "HDR", "VSync".

## 8. Consistent Alignment

- Editable values the user types in (for example, "16") are center-aligned everywhere.
- Use the same alignment for the same kind of control on every screen.

## 9. Positive Names

- Name every option after the thing it turns on, never after turning something off.
- "Yes" / "On" always means the thing named is active. "Off" is never a "Yes".
- Example: "NVIDIA Cache Cleanup: Yes / No", not "NVIDIA cache cleanup off: Yes". "Esync: Yes / No", not "Proton without esync: Yes".
- The launcher translates the choice to whatever the underlying switch expects (e.g. "Esync: No" sets the no-esync switch).

## 10. Logical Order

- Related settings sit together under a heading (e.g. Upscaling: Upscaler, then its Mode, Sharpening and DLSS Preset).
- A parent option comes first, and its dependent options follow directly beneath it.
- Most important and most used settings come first. Niche, untested and troubleshooting settings come last.
- A setting that is not about the page's topic does not go on that page (Language is not a Video setting).

## 11. Deliver Features To The Daily Launcher

- When a feature is finished and verified, merge it into the checkout used by the daily launcher and rebuild its executable so the user can test it on the next start.
- Preserve any unrelated work in that checkout and report any blocker that prevents delivery.

## 12. Match The Launcher Theme

- New UI elements must be consistent with the launcher's existing theme, typography, colors, and interaction patterns.
- Any model adding or changing a front-end feature must capture and visually inspect a screenshot of the finished UI to verify that it matches the theme before delivering it. If a screenshot cannot be captured or inspected, report that verification is blocked rather than claiming it was completed.

## 13. Click To Look, Press The Button To Act

- With mouse and keyboard, clicking a row only selects it and shows its details. It never acts.
- A row that does something (pin, open, download, import, view) has a button on it, and only a click on that button acts. In code this is `Control::Pin`, not `Control::Button`, for every list row whose details pane shows something worth reading before acting (Run History, Mods Browse, assets, releases).
- Keyboard Enter and the gamepad confirm button still act on the selected row. Gamepad and keyboard behavior never changes because of this rule.
- Never make a plain row click pin, open, install, download, or navigate. Reviewers: reject any new `Control::Button` on a list row with a details pane.
