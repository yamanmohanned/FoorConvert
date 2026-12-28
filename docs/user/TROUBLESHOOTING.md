# Troubleshooting

| Problem | Try |
| --- | --- |
| Walls are missing | Check the preparation preview. Switch ink detection to *Adapts to local shading*; turn off *Ignore light grey marks*; raise the render resolution for PDFs. |
| Furniture or hatching became walls | Delete the objects, or crop them out of the region before converting. |
| Lines were straightened that should not be | Turn off *Square nearly right-angled walls* and convert again. |
| A door or window is missing | Insert it with the door, window or opening tool. |
| Lengths are wrong | Set the scale from a longer, clearly dimensioned distance; compare the residuals of several references. |
| A PDF converts badly | Turn off *Use the drawing's own lines* to trace the rendered page instead. |
| Export is disabled | The evaluation has ended; enter a license key. |
| The program closed unexpectedly | Start it again and accept recovery. `last-crash.txt` in `%APPDATA%\com.velqor.floorconvert` holds the version and code location, and no drawing data. |
| Blank window | Install or repair Microsoft Edge WebView2 Runtime. |
