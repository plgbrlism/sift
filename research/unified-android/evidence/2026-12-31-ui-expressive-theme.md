# Expressive theme and shape pass

Date: 2026-12-31. Branch: `phase2/integration`.

## Changes

- Added Material Kolor `5.0.1` and replaced the hand-written theme branch with `DynamicMaterialExpressiveTheme`, `SPEC_2025`, and expressive motion.
- Seed color is the system wallpaper primary on Android 12+ and the sift cyan fallback on Android 11, in System, Light, and Dark modes.
- Settings has an Appearance section with System, Light, and Dark modes plus seven palette styles. Preferences persist in the existing `sift` SharedPreferences.
- App content renders on a theme background surface. System bar icon contrast follows the resolved theme.
- Icon buttons, buttons, text buttons, filter chips, and grouped dropdown menus use Material 3 Expressive shape morphing.
- Settings groups related rows into tonal sections instead of ten equal cards.

## Verification

```text
./android/gradlew -p android :app:compileDebugKotlin :app:testDebugUnitTest
./android/gradlew -p android :app:assembleDebug :app:lintDebug
```

- Unit tests: 11 tests, 0 failures. New coverage: theme preference defaults, round trip, invalid values, palette mapping, generated scheme contrast for all seven palettes, and Appearance controls updating state.
- Lint: 0 errors.
- Debug APK assembled.

## Device verification

Installed the debug APK on the connected Android 14 physical device (`192.168.100.241:44717`) and checked screens in Light and Dark modes.

- Settings shows all theme controls. Switching to Neutral and Fruit salad updates swatches, persisted preferences, and app colors. In Dark mode the selected palette tile persisted after app restart and appeared fully visible in the horizontal row.
- Light mode renders dark status/navigation icons on a light background. Dark mode renders light icons on a dark background. Background surfaces follow the theme.
- Press-and-hold on `Review plan` changes the button corner from pill (42 px filled at row 1884) to rounded rectangle (74 px filled), confirming shape morphing.
- Fixed clipped initial palette selection with a `LazyRow` initialized at the selected palette index.
- Fixed long library title overflow: one-line ellipsis for the library name, up to three lines for metadata.

Visual evidence:

- `ui-smoke/16-expressive-library.png`
- `ui-smoke/17-expressive-settings-dark.png`
- `ui-smoke/18-expressive-settings-light.png`
- `ui-smoke/19-expressive-plan-review.png`
- `ui-smoke/20-expressive-review-normal.png`
- `ui-smoke/21-expressive-review-pressed.png`
