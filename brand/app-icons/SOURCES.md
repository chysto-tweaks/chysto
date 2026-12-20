# Where the icon files come from

The files in `raw/` were downloaded on 2026-12-20 from each program's own site
or repository. `scripts/app-icon-files.py` scales them to 72 px and writes
`src/assets/app-icons/`, which is what the app ships. The icons are trademarks
of their owners and are shown only to identify the programs.

| Program | Source |
| --- | --- |
| Craft suite (16 apps) | `https://getartcraft.com/images/apps/<app>/icon.webp` |
| Playnite | `github.com/JosefNemec/Playnite` · `media/playnite-logo-default.svg` |
| MPC-HC | `github.com/clsid2/mpc-hc` · `src/mpc-hc/res/icon.ico` |
| HandBrake | `github.com/HandBrake/HandBrake` · `gtk/icons/128x128/apps/fr.handbrake.ghb.png` |
| Greenshot | `github.com/greenshot/greenshot` · `src/Greenshot/icons/applicationIcon/Greenshot.svg` |
| NanaZip | `github.com/M2Team/NanaZip` · `Documents/Website/src/assets/images/NanaZip.svg` |
| WinDirStat | `github.com/windirstat/windirstat` · `windirstat/logos/logo_256px.png` |
| Rufus | `github.com/pbatard/rufus` · `res/icons/rufus.ico` |
| Ventoy | `github.com/ventoy/Ventoy` · `ICON/logo_128.png` |
| Flow Launcher | `github.com/Flow-Launcher/Flow.Launcher` · `Artworks/Logo/logo256.png` |
| EarTrumpet | `github.com/File-New-Project/EarTrumpet` · `.chocolatey/logo.png` |
| CrystalDiskMark | `github.com/hiyohiyo/CrystalDiskMark` · `res/DiskMark.ico` |
| SumatraPDF | `github.com/sumatrapdfreader/sumatrapdf` · `src/ng/linux/icons/sumatrapdf-128.png` |
| WinSCP | `github.com/winscp/winscp` · `source/resource/Application.ico` |
| IrfanView | `https://www.irfanview.com/images/favicon.png` |
| paint.net | `https://www.getpaint.net/apple-touch-icon.png` |
| WinRAR | `https://www.rarlab.com/favicon.ico` |
| Everything | `https://www.voidtools.com/favicon.ico` |
| WizTree | `https://diskanalyzer.com/apple-touch-icon.png` |
| CPU-Z | `https://www.cpuid.com/medias/images/softwares/cpu-z.svg` |
| HWMonitor | `https://www.cpuid.com/medias/images/softwares/hwmonitor.svg` |

## From the programs' Chocolatey packages

These six programs' own sites refuse automated requests or publish only a
wordmark, so the icon comes from the `IconUrl` of the program's package on
community.chocolatey.org, which points into the package maintainer's repository.

| Program | Source |
| --- | --- |
| HWiNFO | `github.com/aeliussaionji/chocopkgs` · `icons/HWiNFO.png` (cropped to the mark) |
| MSI Afterburner | `github.com/mikeee/ChocoPackages` · `icons/msiafterburner.png` |
| K-Lite Codec Pack | `github.com/zersh01/chocolatey-k-litecodecpackbasic` · `KLite.png` |
| Revo Uninstaller | `github.com/asheroto/ChocolateyPackages` · `revo-uninstaller/icon.png` |
| GPU-Z | `github.com/TheCakeIsNaOH/chocolatey-packages` · `Icons/gpu-z.png` |
| CrystalDiskInfo | `github.com/mkevenaar/chocolatey-packages` · `icons/crystaldiskinfo.png` |