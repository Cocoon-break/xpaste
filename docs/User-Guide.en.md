# xPaste user guide

[Project and downloads](../README.md) · [中文使用说明](使用说明.md)

This guide covers the English interface on macOS. The [direct downloads](https://github.com/Cocoon-break/xpaste/releases) for macOS and Windows use a Chinese interface. The free sandbox build omits Pro. Features and settings vary by edition.

[Install](#install) · [Quick start](#quick-start) · [Features](#features) · [Settings](#settings) · [Shortcuts](#shortcuts) · [Data and privacy](#data-and-privacy) · [Uninstall](#uninstall) · [Known limitations](#known-limitations)

## Install

The Mac edition requires macOS 13 or later. For the direct edition, choose the Apple silicon or Intel disk image and drag xPaste into Applications. On Windows 10 21H2 or later, use the x64 installer. The Windows edition requires WebView2.

On first launch, review the clipboard notice before enabling history. On macOS, Accessibility lets xPaste paste into another app. You can skip this step and paste manually. Grant Screen Recording access when you want to capture the screen. If macOS asks you to restart xPaste, quit it from the menu bar and reopen it.

## Quick start

1. Copy the sample address `alex@example.com`, then copy `Project meeting`.
2. Click in a blank document. Press **Command Shift V** on Mac or **Ctrl Shift V** on Windows. Type `alex` and press Return. If xPaste only copied the address, switch back to your document and paste with Command V or Ctrl V.
3. Open the panel again. Press Command N and save a snippet named **Meeting** with the body `Meeting on {date} at {time}. Agenda: {cursor}`. Open Snippets, select Meeting and press Return.
4. On Mac, press Option Shift A and drag over the sample address. Choose the text recognition tool. Check the result before pasting it.
5. In the store edition on macOS 26 or later, choose **Settings → Translate** and select English as the target. Copy `明天开会`, select it in the panel and press Command T. If prompted, confirm the source language or download the language pack.

## Features

### Search and organize

Type a word, part of a URL or an app name. Press Tab to accept a source app suggestion. With an empty search box, press Backspace to remove that filter. Pinyin search can match Chinese titles. When English abbreviations produce unwanted results, turn off pinyin in builds that offer the option. Case and accent preferences affect search independently of snippet expansion.

Select a category to narrow the list. Frequently Used sorts clips by use count. Click the star or press Command P to add or remove the selected clip without changing its place in history. Removed clips stay out until you add them again.

A filled star in the list marks a manually added clip, including clips pinned in earlier versions. These clips survive history cleanup. An outlined star marks an automatic entry after three uses by default. Normal retention limits still apply to these entries. To keep an automatic entry, remove it from Frequently Used, then star it again in All.

The timeline shows activity over the last 24 hours. Zoom in to separate nearby copies. Right-click an item for available actions. Undo a deletion within five seconds with Command Z.

### Images and files

Text recognized in images becomes searchable after processing. You can retry recognition from the preview. The store edition uses on-device recognition. If a preferred language is unavailable, check the fallback notice. Screen scale, contrast and small fonts affect results.

File entries refer to the original paths. Moving or deleting a file can break pasting. Optional file content search reads up to 64 KB of supported text per entry, including PDF text on Mac. This option increases local storage use.

### Paste

Press Shift Return for plain text. Command-click several text clips in the order you want, then press Return to join them with line breaks. Select multiple images to preview a collage. A tall image can be split into smaller files. If a destination changes or blocks input, return to the intended field and paste manually. If xPaste reports that the clipboard changed, copy the intended item again before pasting.

### Snippets

Save a selected clip with Command S. Use Command E to edit a snippet. Give each snippet a distinct keyword such as `;meet`. Automatic expansion is off by default. Enable it in Settings and allow it on each snippet you want to expand. Avoid keywords that are prefixes of other keywords. If the editor cannot confirm the exact text range, xPaste skips expansion. Insert the snippet from the panel instead.

| Placeholder | Result |
| --- | --- |
| `{date}` | Local date, normally YYYY-MM-DD |
| `{time}` | Local time, normally HH:mm |
| `{clipboard}` | Current clipboard text when available |
| `{cursor}` | Desired insertion point after pasting |

The store edition can use system date and time formats. If you ignore case for English letters, resolve collisions such as `;sig` and `;SIG` first. Export text snippets before removing the app. Image and file snippets need separate backups.

### Translation

Select text in another app and press Option Shift T, or translate a clip from the panel. Choose your primary target under Translate. A second language lets you translate back when the source matches the primary language. For short or ambiguous text, check the source before translating. Review the language label on saved translations before reusing them. The store edition uses system translation on macOS 26 or later. Supported pairs depend on macOS and installed language packs.

### Search text in images

On Mac, choose a recognition language in Settings under Search. If this Mac lacks your saved language, xPaste keeps that preference and uses automatic detection. Choose Auto to clear the preference. Recognizing the same image again keeps its saved translation if the text is unchanged.

### Capture, annotate and record

Drag to select a region, then annotate, copy, save or pin it. Floating Images stay on screen as references. Use Scrolling Screenshot for longer content. A scrolling capture over 50 MB can be copied without entering history. Screen recording is available on Mac. Check microphone and system audio options before recording. Press the recording shortcut again to stop.

### Wellness Reminders and compact mode

Set break and water intervals in Settings. Pause reminders from the menu when you need quiet time. In compact mode, press Space with an empty search box to preview the selection.

### Pro tools

| Tool | How to use it |
| --- | --- |
| Quick Notes | Keep a copied item visible as a note. |
| Paste Queue | Collect items, then paste them in order. Use the back shortcut to revisit the previous item. |
| Meme Maker | Use Shift Return for a new line in a caption. Check the preview, then press Return to finish. |
| Edit Text in Images | Select a text region and revise it. Save a separate copy to keep the original. |
| Mixer | Available in the direct Pro edition only. Review the configured service before sending any content. |

If your edition includes Pro, open Settings → Pro to check availability and manage purchases.

## Settings

In the store edition, press Command comma and choose **General → Language**. Select the system language, English or Simplified Chinese. From a Chinese interface, look for **通用 → 界面语言**. Changing the interface leaves your clips, keyboard layout, translation preferences and store currency alone.

Set retention limits, exclude apps and review sensitive-content filtering before copying confidential material. Use the shortcut recorder if a combination conflicts with another app.

## Menu bar and system tray

Use the menu bar icon on Mac or the tray icon on Windows to open the panel, pause or resume recording, reach Settings or quit. Hiding the panel leaves xPaste running.

## Shortcuts

On Windows substitute Ctrl for Command and Alt for Option. The shortcuts shown in Settings take precedence over these defaults.

| Action | Mac shortcut |
| --- | --- |
| Open history | Command Shift V |
| Select a clip and paste | Up or Down, then Return |
| Paste a numbered clip | Command 1–9 |
| Change category | Command Left or Right |
| Add to or remove from Frequently Used | Command P |
| Translate a clip or selected text | Command T or Option Shift T |
| New, save or edit snippet | Command N, Command S or Command E |
| Screenshot or record screen | Option Shift A or Option Shift R |
| Pin image to screen | Command Shift P |
| Quick Notes | Option Shift N |
| Paste Queue or go back | Option Shift B or Option Shift Z |
| Meme Maker or Edit Text in Images | Option Shift E or Option Shift G |
| Cancel selection, clear search or hide | Esc |

## Data and privacy

History is stored in a local SQLite database without separate database encryption. The store edition uses its own sandbox. Direct builds use `~/Library/Application Support/xPaste/` on Mac or `%APPDATA%\xPaste\` on Windows. When automatic expansion is active, recent typing is matched in memory. Pause history before copying sensitive material. Clearing history preserves manually starred clips, snippets and separately saved work.

The store edition uses on-device translation and recognition. App Store purchases and language downloads can require a connection. Direct builds can contact update and license services or send content to a configured translation or AI service when you use those features.

## Uninstall

Back up snippets and saved work first. Quit xPaste. On Mac, move the app to the Trash. On Windows, uninstall it from Settings → Apps. Review the option to remove application data carefully. Removing local data can permanently erase history.

## Known limitations

Protected fields, elevated apps and missing permissions can prevent automatic pasting. Some editors handle cursor movement differently. A previously saved translation can reflect an earlier language choice. If an item looks wrong, check its source and language before pasting.
