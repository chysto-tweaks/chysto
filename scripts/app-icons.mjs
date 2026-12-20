// Builds src/app-icons.json: one small SVG per program of the catalog, taken
// from icon sets installed as dev dependencies. Run it after changing the
// table below or catalog/apps.toml:  npm run icons
//
// The result is checked in, so building the app does not need this script.
// A program with no icon in any set may have one as a file in
// src/assets/app-icons (made by scripts/app-icon-files.py from the programs'
// own sites); one with neither keeps its letter tile in the interface.

import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");

/**
 * Winget id → icons to try, best first, as "set:name".
 * Sets: logos and selfhst are full colour, devicon mostly so, si (Simple
 * Icons) is one colour and is drawn in the brand's own colour.
 */
const ICONS = {
  // Craft suite: the sets have the suite's mark only, which its launcher also
  // carries. The apps' own icons are files (see below).
  "ArtCraft.ArtCraft": ["selfhst:artcraft"],
  "ArtCraft.CraftLauncher": ["selfhst:artcraft"],

  "Mozilla.Firefox": ["logos:firefox"],
  "Google.Chrome": ["logos:chrome"],
  "Brave.Brave": ["logos:brave"],
  "Vivaldi.Vivaldi": ["logos:vivaldi-icon"],
  "Opera.Opera": ["logos:opera"],
  "Zen-Team.Zen-Browser": ["selfhst:zen-browser", "si:zenbrowser"],
  "LibreWolf.LibreWolf": ["selfhst:librewolf"],

  "Discord.Discord": ["logos:discord-icon"],
  "Telegram.TelegramDesktop": ["logos:telegram"],
  "OpenWhisperSystems.Signal": ["logos:signal", "selfhst:signal"],
  "Zoom.Zoom": ["logos:zoom-icon"],
  "SlackTechnologies.Slack": ["logos:slack-icon"],
  "Mozilla.Thunderbird": ["selfhst:thunderbird"],

  "Valve.Steam": ["selfhst:steam", "si:steam"],
  "EpicGames.EpicGamesLauncher": ["selfhst:epic-games", "si:epicgames"],
  "GOG.Galaxy": ["selfhst:gog", "si:gogdotcom"],
  "ElectronicArts.EADesktop": ["si:ea"],
  "Ubisoft.Connect": ["si:ubisoft"],
  "Playnite.Playnite": ["selfhst:playnite"],
  "HeroicGamesLauncher.HeroicGamesLauncher": ["selfhst:heroic-games-launcher", "si:heroicgameslauncher"],

  "VideoLAN.VLC": ["selfhst:vlc", "si:vlcmediaplayer"],
  "shinchiro.mpv": ["selfhst:mpv", "si:mpv"],
  "Spotify.Spotify": ["logos:spotify-icon"],
  "Apple.iTunes": ["si:itunes"],
  "OBSProject.OBSStudio": ["selfhst:obs-studio", "si:obsstudio"],
  "HandBrake.HandBrake": ["selfhst:handbrake"],
  "Audacity.Audacity": ["selfhst:audacity"],

  "GIMP.GIMP.3": ["selfhst:gimp", "devicon:gimp"],
  "KDE.Krita": ["selfhst:krita", "si:krita"],
  "Inkscape.Inkscape": ["selfhst:inkscape-light", "devicon:inkscape"],
  "BlenderFoundation.Blender": ["logos:blender"],
  "Figma.Figma": ["logos:figma"],
  "ShareX.ShareX": ["selfhst:sharex", "si:sharex"],

  "7zip.7zip": ["selfhst:7-zip", "si:7zip"],
  "Microsoft.PowerToys": ["selfhst:microsoft-powertoys"],
  "Notepad++.Notepad++": ["selfhst:notepad-plus-plus"],
  "qBittorrent.qBittorrent": ["selfhst:qbittorrent"],
  "AnyDesk.AnyDesk": ["selfhst:anydesk", "si:anydesk"],
  "TeamViewer.TeamViewer": ["selfhst:teamviewer-light", "selfhst:teamviewer"],
  "Flow-Launcher.Flow-Launcher": ["selfhst:flow-launcher"],

  "TheDocumentFoundation.LibreOffice": ["selfhst:libreoffice-light", "si:libreoffice"],
  "ONLYOFFICE.DesktopEditors": ["selfhst:onlyoffice"],
  "Adobe.Acrobat.Reader.64-bit": ["selfhst:adobe-acrobat"],
  "Obsidian.Obsidian": ["logos:obsidian-icon"],
  "Notion.Notion": ["logos:notion-icon"],

  "Microsoft.VisualStudioCode": ["logos:visual-studio-code"],
  "Git.Git": ["logos:git-icon"],
  "GitHub.GitHubDesktop": ["selfhst:github-desktop", "si:github"],
  "Microsoft.WindowsTerminal": ["selfhst:windows-terminal"],
  "Microsoft.PowerShell": ["devicon:powershell"],
  "OpenJS.NodeJS.LTS": ["logos:nodejs-icon"],
  "Python.Python.3.14": ["logos:python"],
  "Rustlang.Rustup": ["si:rust"],
  "GoLang.Go": ["logos:go"],
  "Docker.DockerDesktop": ["logos:docker-icon"],
  "JetBrains.Toolbox": ["selfhst:jetbrains-toolbox", "logos:jetbrains-icon"],
  "Postman.Postman": ["logos:postman-icon"],
  "PuTTY.PuTTY": ["selfhst:putty", "devicon:putty"],

  "Microsoft.VCRedist.2015+.x64": ["logos:visual-studio"],
  "Microsoft.DotNet.DesktopRuntime.8": ["logos:dotnet"],
  "Microsoft.DotNet.DesktopRuntime.10": ["logos:dotnet"],
  "Microsoft.DirectX": ["logos:microsoft-icon"],

  "Google.GoogleDrive": ["logos:google-drive"],
  "Dropbox.Dropbox": ["logos:dropbox"],
  "Nextcloud.NextcloudDesktop": ["selfhst:nextcloud"],

  "Bitwarden.Bitwarden": ["selfhst:bitwarden"],
  "KeePassXCTeam.KeePassXC": ["selfhst:keepassxc"],
  "Proton.ProtonVPN": ["selfhst:proton-vpn", "si:protonvpn"],
  "Cloudflare.Warp": ["selfhst:cloudflare-warp", "logos:cloudflare-icon"],
  "WireGuard.WireGuard": ["selfhst:wireguard"],
  "Malwarebytes.Malwarebytes": ["si:malwarebytes"],
};

/** One icon may not weigh more than this; the whole file is part of the exe. */
const MAX_BODY = 24_000;

const iconifySet = (name) =>
  JSON.parse(readFileSync(join(root, "node_modules/@iconify-json", name, "icons.json"), "utf8"));
const sets = { logos: iconifySet("logos"), selfhst: iconifySet("selfhst"), devicon: iconifySet("devicon") };
const simple = Object.values(await import(pathToFileURL(join(root, "node_modules/simple-icons/index.mjs")).href));
const simpleBySlug = new Map(simple.filter((icon) => icon?.slug).map((icon) => [icon.slug, icon]));

/** A dark brand colour would vanish on the app's dark tiles; such a mark is drawn in the text colour. */
function visible(hex) {
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16));
  return (0.299 * r + 0.587 * g + 0.114 * b) / 255 > 0.25;
}

function find(source) {
  const [set, name] = source.split(":");
  if (set === "si") {
    const icon = simpleBySlug.get(name);
    if (!icon) return null;
    return { body: `<path d="${icon.path}"/>`, box: "0 0 24 24", color: visible(icon.hex) ? `#${icon.hex}` : null };
  }
  const data = sets[set];
  const icon = data.icons[name] ?? data.icons[data.aliases?.[name]?.parent];
  if (!icon) return null;
  const width = icon.width ?? data.width ?? 16;
  const height = icon.height ?? data.height ?? 16;
  return { body: icon.body, box: `${icon.left ?? 0} ${icon.top ?? 0} ${width} ${height}` };
}

/** The icons are drawn many to a page, so the ids inside each one get a prefix of their own. */
function ownIds(body, prefix) {
  const ids = [...body.matchAll(/\bid="([^"]+)"/g)].map((match) => match[1]);
  let out = body;
  for (const id of ids) {
    const escaped = id.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
    out = out
      .replace(new RegExp(`\\bid="${escaped}"`, "g"), `id="${prefix}${id}"`)
      .replace(new RegExp(`url\\(#${escaped}\\)`, "g"), `url(#${prefix}${id})`)
      .replace(new RegExp(`href="#${escaped}"`, "g"), `href="#${prefix}${id}"`);
  }
  return out;
}

/** The bodies are put into the page as markup, so anything that could run or load is refused. */
function unsafe(body) {
  return /<script|<foreignObject|<iframe|<image|\son\w+\s*=|javascript:|href="(?!#)/i.test(body);
}

const ids = [...readFileSync(join(root, "catalog/apps.toml"), "utf8").matchAll(/^id = "(.+)"$/gm)].map((m) => m[1]);
const filesDir = join(root, "src/assets/app-icons");
const files = new Set(existsSync(filesDir) ? readdirSync(filesDir).map((name) => name.replace(/\.(png|svg)$/, "")) : []);
const result = {};
const report = { missing: [], notInCatalog: Object.keys(ICONS).filter((id) => !ids.includes(id)), refused: [] };

ids.forEach((id, index) => {
  for (const source of ICONS[id] ?? []) {
    const icon = find(source);
    if (!icon) continue;
    if (unsafe(icon.body) || icon.body.length > MAX_BODY) {
      report.refused.push(`${id} (${source}, ${icon.body.length} chars)`);
      continue;
    }
    result[id] = { ...icon, body: ownIds(icon.body, `i${index}-`), from: source };
    return;
  }
  if (!files.has(id)) report.missing.push(id);
});

const file = join(root, "src/app-icons.json");
writeFileSync(file, JSON.stringify(result, null, 1) + "\n");
const bySet = Object.values(result).reduce((n, icon) => ({ ...n, [icon.from.split(":")[0]]: (n[icon.from.split(":")[0]] ?? 0) + 1 }), {});
const asFile = ids.filter((id) => !result[id] && files.has(id)).length;
console.log(`${Object.keys(result).length + asFile} of ${ids.length} programs have an icon`, { ...bySet, files: asFile });
console.log(`file: ${(readFileSync(file).length / 1024).toFixed(0)} KB`);
for (const [what, list] of Object.entries(report)) if (list.length) console.log(`${what} (${list.length}): ${list.join(", ")}`);
