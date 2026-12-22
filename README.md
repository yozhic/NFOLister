# NFOLister

ᴇɴɢ | [ʀᴜꜱ](docs/README_RU.md)  

> [!WARNING]
> Made by a robot.

A Total Commander plugin for viewing ASCII art, usually `.nfo`, `.diz` or `.asc` files.  

> [!IMPORTANT]
> **Requirements.** The plugin needs:  
> - Total Commander 10 or later (11 recommended);
> - Windows 10 or later (11 recommended).

Built on the engine of [iNFekt NFO Viewer](https://github.com/syndicodefront/infekt) (the `infekt-core` library). The iNFekt interface is not used.  
Code written with Claude Opus 5.5 \<noreply@anthropic.com\>.  

- [Screenshots](#screenshots)
- [Description](#description)
- [Installation](#installation)
- [Keyboard shortcuts](#keyboard-shortcuts)
- [Settings](#settings)
- [Interface languages](#interface-languages)
- [License](#license)
- [Acknowledgements](#acknowledgements)

## Screenshots

<img src="https://github.com/yozhic/NFOLister/blob/main/screenshots/dos-light.png" width="120"> <img src="https://github.com/yozhic/NFOLister/blob/main/screenshots/dos-dark.png" width="120"> <img src="https://github.com/yozhic/NFOLister/blob/main/screenshots/cyberdisco-dark.png" width="120"> <img src="https://github.com/yozhic/NFOLister/blob/main/screenshots/crt-dark.png" width="120"> <img src="https://github.com/yozhic/NFOLister/blob/main/screenshots/tc-panels-dark.png" width="120">

## Description

The plugin comes in a 32-bit build (`NFOLister.wlx`) and a 64-bit build (`NFOLister.wlx64`).  
The plugin detects the file encoding automatically. It supports CP 437, UTF-8, UTF-16, Windows-1252 and their variants.  
You can set the colors of interface elements and ASCII art separately for light and dark mode.  

ASCII art has two display modes:
- **Rendered** — block characters are drawn as shapes, with a glow effect (halos);
- **Classic** — block characters use the font's own glyphs.

The plugin opens with <kbd>F3</kbd> or <kbd>Ctrl+Q</kbd> (Quick View). Keys used by Lister keep running Lister commands. The plugin handles only its own shortcuts, listed [below](#keyboard-shortcuts), and only while its window has the focus.

In the plugin window you can use:  
- in the status bar:  
  - switch the display mode;
  - choose a display theme;
  - change the zoom;
  - choose an encoding;
- in the context menu of the view area:  
  - selection and copy commands;
  - export to PNG, HTML or PDF.

ASCII art uses color themes. There are 10 in total: 2 built-in and 8 user themes. Three of the user themes come pre-configured. Built-in themes:

1. **Default** — cannot be turned off, edited or deleted.
2. **TC Panels** — can be turned off and its values can be edited. Its name cannot be changed and it cannot be deleted. Its colors come from `wincmd.ini`.

The three pre-configured user themes are **DOS**, **CRT** and **Cyberdisco**. You can set up the other five user themes yourself. See [how](#sections-theme1-theme8).

The interface language is set in the [settings](#section-preferences). You can edit the included translation or [add a new one](#interface-languages).

## Installation

1. Download `NFOLister-<version>.zip` from the Releases section. You can also get the Prerelease test build from the Actions section.
2. Double-click the archive in a Total Commander panel, then click OK in the dialogs.
3. Restart Total Commander.

## Keyboard shortcuts

<table>
    <tr>
        <th>Shortcut</th>
        <th>Description</th>
    </tr>
    <tr>
        <td><kbd>R</kbd></td>
        <td>Switch to Rendered view.</td>
    </tr>
    <tr>
        <td><kbd>C</kbd></td>
        <td>Switch to Classic view.</td>
    </tr>
    <tr>
        <td><kbd>[</kbd> / <kbd>]</kbd></td>
        <td>Switch to the previous / next ASCII art theme (wraps around).</td>
    </tr>
    <tr>
        <td><nobr><kbd>Ctrl+mouse wheel</kbd></nobr></td>
        <td>Zoom in 5% steps, from 30% to 400%.</td>
    </tr>
    <tr>
        <td><kbd>+</kbd> / <kbd>-</kbd><br>
            <kbd>Ctrl++</kbd> / <kbd>Ctrl+-</kbd></td>
        <td>Zoom through the steps 30%, 50%, 67%, 80%, 90%, 100%, 110%, 125%, 150%, 175%, 200%, 250%, 300% and 400%.</td>
    </tr>
    <tr>
        <td><kbd>Ctrl+0</kbd></td>
        <td>Reset the zoom to 100%.</td>
    </tr>
    <tr>
        <td><kbd>Ctrl+A</kbd></td>
        <td>Select the text only, without the graphic blocks. When copied, the blocks become spaces.</td>
    </tr>
    <tr>
        <td><kbd>Ctrl+Shift+A</kbd></td>
        <td>Select everything: text and blocks.</td>
    </tr>
    <tr>
        <td><em>Mouse clicks on text</em></td>
        <td><em>Double-click</em> — select a word.<br>
            <em>Double-click and drag</em> — extend the selection word by word.<br>
            <em>Triple-click</em> — select a line, without blocks and without the spaces at its edges.<br></td>
    </tr>
    <tr>
        <td><kbd>Ctrl+C</kbd></td>
        <td>Copy the selection to the clipboard.</td>
    </tr>
    <tr>
        <td><kbd>Esc</kbd></td>
        <td>If text is selected, clear the selection. If nothing is selected, the result depends on the mode: in F3 mode, Esc closes the Lister window; in Ctrl+Q mode, Esc does nothing.</td>
    </tr>
    <tr>
        <td><kbd>F7</kbd><br>
            <kbd>Ctrl+F</kbd></td>
        <td>Open the Lister search dialog.</td>
    </tr>
    <tr>
        <td><kbd>F3</kbd><br>
            <kbd>Shift+F3</kbd></td>
        <td>Highlight the next match of the text typed in the Lister search dialog. Each press moves down the document; the search stops at the end. With <kbd>Shift</kbd>, the search moves up and stops at the top.</td>
    </tr>
</table>

Lister handles the keys <kbd>1</kbd> to <kbd>8</kbd>, <kbd>N</kbd> and <kbd>P</kbd>.

## Settings

The plugin reads the settings file `NFOLister.ini` from one of two places, in this order:

1. The plugin folder.
2. The folder that contains `wincmd.ini`.

The file is encoded in UTF-8, with or without a BOM. Settings are grouped into sections. To change a setting, type its new value after the `=` sign.  

> [!TIP]
> Default values are shown in bold in the tables below.  
>  
> Colors use hexadecimal RGB codes (red, green, blue). For example, `#ff0000` is red.

### Section `[Cache]`

You don't need to edit this section. The plugin updates it automatically.

### Section `[Preferences]`

The main plugin settings.  

<table>
    <tr>
        <th>Setting</th>
        <th>Values</th>
        <th>Description</th>
    </tr>
    <tr>
        <td><tt>UITheme</tt></td>
        <td><b><tt>tc</tt></b><br>
            <tt>light</tt><br>
            <tt>dark</tt></td>
        <td>— the color scheme for interface elements:
            <ul>
                <li><tt>tc</tt> — follows Total Commander, light or dark;</li>
                <li><tt>light</tt> — always light;</li>
                <li><tt>dark</tt> — always dark.</li>
            </ul></td>
    </tr>
    <tr>
        <td><tt>Language</tt></td>
        <td><b><tt>eng</tt></b><br>
            <nobr><em>language code</em></nobr></td>
        <td>— the interface language.<br>
            The <em>language code</em> is three Latin letters. It must match the name of a translation file in the <tt>langs</tt> folder next to the plugin.<br>
            The default, <tt>eng</tt>, is English, which is built into the plugin.</td>
    </tr>
    <tr>
        <td><tt>ClassicFont</tt></td>
        <td><b><tt>Consolas</tt></b><br>
            <nobr><em>font name</em></nobr></td>
        <td>— the font for Classic view.</td>
    </tr>
    <tr>
        <td><tt>ClassicFontSize</tt></td>
        <td><b><tt>10</tt></b><br>
            <em>pt</em></td>
        <td>— the font size in points (pt) for Classic view.</td>
    </tr>
    <tr>
        <td><tt>RenderedFont</tt></td>
        <td><b><tt>Consolas</tt></b><br>
            <em>font name</em></td>
        <td>— the font for Rendered view.</td>
    </tr>
    <tr>
        <td><tt>RenderedFontSize</tt></td>
        <td><b><tt>0</tt></b><br>
            <em>pt</em></td>
        <td>— the font size in points (pt) for Rendered view. At <tt>0</tt>, the letters fit the cell height set by <tt>BlockHeight</tt>.</td>
    </tr>
    <tr>
        <td><tt>BlockWidth</tt></td>
        <td><b><tt>7</tt></b><br>
            <em>px</em></td>
        <td>— the block width in pixels (px) in Rendered view.</td>
    </tr>
    <tr>
        <td><tt>BlockHeight</tt></td>
        <td><b><tt>12</tt></b><br>
            <em>px</em></td>
        <td>— the block height in pixels (px) in Rendered view.</td>
    </tr>
    <tr>
        <td><tt>Glow</tt></td>
        <td><b><tt>1</tt></b><br>
            <tt>0</tt></td>
        <td>— turns the glow effect on or off in Rendered view.</td>
    </tr>
    <tr>
        <td><tt>GlowRadius</tt></td>
        <td><b><tt>15</tt></b><br>
            <em>from</em> <tt>0</tt> <em>to</em> <tt>64</tt></td>
        <td>— the glow radius (halo) in pixels at 100% zoom, in Rendered view.</td>
    </tr>
    <tr>
        <td><tt>LinkUnderline</tt></td>
        <td><b><tt>1</tt></b><br>
            <tt>0</tt></td>
        <td>— turns the underline of links (web addresses) on or off.</td>
    </tr>
    <tr>
        <td><tt>DebugLog</tt></td>
        <td><b><tt>0</tt></b><br>
            <tt>1</tt></td>
        <td>— turns on or off the diagnostic report in <tt>%TEMP%\NFOLister.log</tt>. Use it to find the cause of a problem.</td>
    </tr>
</table>

### Section `[UIStatusBar]`

The look of the status bar.

<table>
    <tr>
        <th>Setting</th>
        <th>Values</th>
        <th>Description</th>
    </tr>
    <tr>
        <td><tt>Font</tt></td>
        <td><b><tt>Segoe UI</tt></b><br>
            <em>font name</em></td>
        <td>— the font for the status bar labels.</td>
    </tr>
    <tr>
        <td><tt>FontSize</tt></td>
        <td><b><tt>9</tt></b><br>
            <em>pt</em></td>
        <td>— the font size in points (pt) for the status bar labels.</td>
    </tr>
    <tr>
        <td><tt>Light...</tt></td>
        <td><tt>#RRGGBB</tt></td>
        <td>— the status bar colors in light mode.</td>
    </tr>
    <tr>
        <td><tt>Dark...</tt></td>
        <td><tt>#RRGGBB</tt></td>
        <td>— the status bar colors in dark mode.</td>
    </tr>
</table>

### Section `[Themes]`

You don't need to edit this section. The plugin updates it automatically.

### Sections `[Theme1]`-`[Theme8]`

Settings for the ASCII art themes. You can use any values. A setting you leave out takes its value from the built-in Default theme.

<table>
    <tr>
        <th>Setting</th>
        <th>Values</th>
        <th>Description</th>
    </tr>
    <tr>
        <td><tt>Name</tt></td>
        <td><em>theme name</em></td>
        <td>— the name of the theme in the theme menu. Use any name you like.</td>
    </tr>
    <tr>
        <td><nobr><tt>Name-&lt;lng&gt;</tt></nobr></td>
        <td><em>theme name</em></td>
        <td><em>Optional.</em><br>
            <tt>&lt;lng&gt;</tt> — the value of <tt>Language</tt> in the <tt>[Preferences]</tt> section.<br>
            <em>Theme name</em> — any name. The theme menu shows it when the language <tt>&lt;lng&gt;</tt> is selected.<br>
            For example, the name from <tt>Name-rus</tt> appears in the menu when <tt>Language=rus</tt>.</td>
    </tr>
    <tr>
        <td><tt>Show</tt></td>
        <td><tt>1</tt><br>
            <tt>0</tt></td>
        <td>— shows (<tt>1</tt>) or hides (<tt>0</tt>) the theme in the theme menu.</td>
    </tr>
    <tr>
        <td><tt>Light...</tt></td>
        <td><tt>#RRGGBB</tt></td>
        <td>— the theme colors in light mode.</td>
    </tr>
    <tr>
        <td><tt>LightGlow</tt></td>
        <td><tt>#RRGGBBAA</tt><br>
            <tt>#RRGGBB</tt></td>
        <td>— the glow color in Rendered view, in light mode.<br>
            <tt>AA</tt> sets the opacity: <tt>ff</tt> is fully opaque, <tt>00</tt> is fully transparent, and <tt>80</tt> is semi-transparent.</td>
    </tr>
    <tr>
        <td><tt>Dark...</tt></td>
        <td><tt>#RRGGBB</tt></td>
        <td>— the theme colors in dark mode.</td>
    </tr>
    <tr>
        <td><tt>DarkGlow</tt></td>
        <td><tt>#RRGGBBAA</tt><br>
            <tt>#RRGGBB</tt></td>
        <td>— the glow color in Rendered view, in dark mode.<br>
            <tt>AA</tt> sets the opacity: <tt>ff</tt> is fully opaque, <tt>00</tt> is fully transparent, and <tt>80</tt> is semi-transparent.</td>
    </tr>
</table>


### Section `[TCPanels]`

The colors of the built-in `TC Panels` theme. The plugin calculates them automatically from the file panel settings in `wincmd.ini`. To override a color, copy the setting from one of the `[Theme...]` sections and give it your own value. To hide this theme in the theme menu, set `Show=0`. You cannot change the name `TC Panels`.

## Interface languages

Translations of the interface text are in the `langs` subfolder of the plugin folder. The files have the `.lng` extension. The file name is a code of the language in three Latin letters. Any three Latin letters work, but we recommend the ISO 639 codes, for example `rus` for Russian or `ell` for Greek.

A translation file has one `key=translation` line per text. The encoding is UTF-8, with or without a BOM. Lines that start with `;` are comments. `%1` and `%2` are values that the plugin inserts, for example the size of a picture.

The plugin comes with a Russian translation, `rus.lng`, and a template for other languages, `template.lng`. English is built in. It also fills in any text that a translation leaves out.

To translate theme names, use the [`Name-<lng>`](#sections-theme1-theme8) setting.

## License

GPL-2.0, the same license as iNFekt. See [LICENSE.txt](LICENSE.txt). Changes to the engine are listed in `vendor/PATCHES.md`.

## Acknowledgements

Thanks to @flakes from [syndicodefront](https://github.com/syndicodefront) for [iNFekt NFO Viewer](https://infekt.ws).
