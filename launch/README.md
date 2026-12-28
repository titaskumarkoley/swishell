# Launch film

The film on the front page, 39 seconds, 1920 by 1080, 60 pictures a second. Its picture is drawn by code in a canvas, and its music and sounds are worked out from numbers. There are no recordings and no samples in it.

The app in the film is a drawing after `src/view.rs`: same colours, texts, icons and sizes, larger than life. Folders, commits, servers and the results of commands are made up. In the app, output appears without the flights and cuts of the film.

| File | What it is |
| --- | --- |
| `source/cues.js` | When things happen, in beats of 140 a minute. Picture and sound both read it. |
| `source/film.js` | The scenes. |
| `source/ui.js` | The app's blocks, menus, buttons and title bar. |
| `source/kit.js` | Movement, type, light, the logo, the themes and the space with depth. |
| `source/score.py` | Music and sounds. |
| `source/studio.mjs`, `source/film.html` | Draws every picture in a hidden browser and hands it to FFmpeg. |

## Build it

You need Node, Google Chrome, FFmpeg, and Python with numpy and scipy, on Windows 11 for its fonts.

```powershell
cd launch\source
node cues.mjs
python score.py work/score.wav
node studio.mjs --out=work/picture.mp4 --limit=3000
ffmpeg -i work/picture.mp4 -i work/score.wav -c:v copy -c:a aac -b:a 256k -shortest work/film.mp4
```

The two files in `docs/media` are made from that one:

```powershell
ffmpeg -i work/film.mp4 -vf "hqdn3d=1.2:1:2:2" -c:v libx264 -preset slow -crf 25 -x264-params aq-mode=3 -pix_fmt yuv420p -c:a aac -b:a 192k -movflags +faststart ../../docs/media/launch.mp4
ffmpeg -i work/film.mp4 -an -vf "hqdn3d=3:2:4:4,fps=18,scale=800:-2:flags=lanczos" -c:v libwebp_anim -preset picture -quality 84 -compression_level 4 -g 20 -keyint_min 10 -loop 0 ../../docs/media/launch.webp
```

To look at single moments, given in seconds: `node studio.mjs --stills=4.2,12.5 --out=work/stills`.
