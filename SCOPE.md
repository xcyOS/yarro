# Scope

What yarro takes on, what it declines, and how a new idea is judged.

## What yarro is

The pixel-art desktop of xcyOS, for the syndr Wayland compositor and, as a fully supported second backend, niri: one
shell that draws everything itself and a small family of apps (files, view, play, shot, greet, monitor). It aims to be **light, understandable and trustworthy**:
it costs almost nothing when idle, it explains what is happening and why, and it never loses your work or your settings.

## Identity (decided 2026-12-08)

**A pixel-art desktop that tells you what it's doing.**
- **Shapes are pixel art:** edges, icons, buttons, the bar and animations sit on whole pixels, never smoothed. Pixel fonts for titles and small labels.
- **Text you read stays readable:** settings, notifications, file names and long text use the clean UI font.
- **Behaviour is the identity:** yarro says what happens and why, never loses your work or settings, and costs almost nothing when idle.
- Themes (also ones inspired by other desktops) are variations inside this pixel language, never a swap of the identity.

## How an idea is judged

Every new card answers these five questions. An idea that fails one needs a written reason in the plan.

1. **Does it need the desktop?** If an existing program does it well, yarro points to that program instead.
2. **Does it sharpen something that exists?** Making a daily action reliable comes before adding a new one.
3. **Who maintains it in a year?** One maintainer: every feature must be small enough to keep working.
4. **What does it cost when idle?** Nothing, or it loads on demand.
5. **Can it be explained in one sentence?** And when it fails, does it say what happened, why and what to do?

## In scope

- The shell: bar, dock, launcher, notifications, control panel, lock screen, widgets, settings, OSDs.
- The app family and how it works together: shared keys, shared text fields, shared look, previews, actions.
- Keeping the machine healthy and honest: health checks, safe updates, rollback, crash recovery.
- Games that just run (the runtime around them, not a game store).
- Accessibility, keyboard use, right-to-left text and translations, in every part.

## Out of scope

- Compositors other than syndr and niri, and X11 sessions.
- A Linux distribution, install images, or a package manager of its own.
- A software store, a backup app or audio effects (yarro points to existing ones).
- A global menu or HUD of running apps' menus (modern toolkits no longer export them).
- KDE-style Activities (named workspace layouts cover the useful part).
- An assistant, cloud features, telemetry, or anything that sends data without a visible setting.
- Security-centre or antivirus claims.
- A plugin system before the action registry and permissions are settled (planned later, X5).

## Decisions (2026-12-08)

- **No software store of yarro's own.** Existing stores (Bazaar, GNOME Software, Discover) do it well; yarro's updates
  page shows Flatpak updates beside system and yarro updates.
- **Good defaults first.** A setting exists where people really differ or where accessibility needs it; a value fixed
  by design stays a constant, with its reason written down.
