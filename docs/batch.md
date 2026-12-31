# Many videos at once

One scene and one table make one video for every row: a title for each speaker, an offer for each shop.

## 1. A scene with names

Values that start with `let` can come from the table. The title template has several, such as `headline` and `subtitle`:

```powershell
chitrak new title-card talks
chitrak inspect talks/project.scene
```

`inspect` lists them.

## 2. The table

Make it in Excel, Google Sheets or a text editor. The first row holds the names, each further row makes one video.

| headline | subtitle | line-colour |
|---|---|---|
| Growing coffee | Asha Rao, 10:00 | |
| Roasting at home | Ben Cole, 11:30 | #1FB5A8 |

Save it as **CSV UTF-8** next to the folder. In a text editor it looks like this:

<!-- file: talks.csv -->
```
headline,subtitle,line-colour
Growing coffee,"Asha Rao, 10:00",
Roasting at home,"Ben Cole, 11:30",#1FB5A8
```

An empty cell keeps the value of the scene. For photos or models, write the file's name; the file belongs in the scene's folder.

## 3. Make them

```powershell
chitrak batch talks/project.scene --data talks.csv -o "videos/{headline}.mp4"
```

<!-- picture: batch-1 from talks/project.scene, frame 90, 640x360, headline=Growing coffee, subtitle=Asha Rao\, 10:00 -->
<!-- picture: batch-2 from talks/project.scene, frame 90, 640x360, headline=Roasting at home, subtitle=Ben Cole\, 11:30, line-colour=#1FB5A8 -->
| Growing coffee.mp4 | Roasting at home.mp4 |
|---|---|
| ![Title: Growing coffee, Asha Rao, 10:00, with an orange line](pictures/batch-1.png) | ![Title: Roasting at home, Ben Cole, 11:30, with a green line](pictures/batch-2.png) |

- `{headline}` puts that cell in the file's name. `{row}` is the number of the row.
- End the name with `.png` and add `--frame 90` for pictures instead of videos.
- **All rows are checked first.** With a mistake in any row, nothing is made, and you see the line of the table.
- Your scene, table, photos and fonts are never overwritten. Videos from an earlier batch are.

Look at two or three results before you send them out: a very long name may not fit in the picture.
