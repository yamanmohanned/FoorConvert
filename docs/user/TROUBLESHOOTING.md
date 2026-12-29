# Troubleshooting

| Problem | Try |
| --- | --- |
| A photograph comes out skewed or bent | Turn off *Correct photographs*, use *Correct perspective* to set the four corners of the sheet, and convert again. |
| Part of the drawing was blanked away | It was taken for the table around a sheet. Turn off *Correct photographs*. |
| The table or the edge of the paper became walls | Set the four corners with *Correct perspective*. |
| Walls are missing | Check the preparation preview. Switch ink detection to *Adapts to local shading*; turn off *Ignore light grey marks*; raise the render resolution for PDFs. |
| Furniture became walls | Delete the objects, or crop them out of the region before converting. |
| A hatched floor or section became walls | Switch off *Read hatched walls as solid* and convert again. |
| Hatched walls are missing | Only 45° hatching is read. Draw the missing walls with the wall tool. |
| A dimension or room name is wrong or missing | Text is read by recognition and can fail. Type the value, or set the scale from two clicks. |
| Lines were straightened that should not be | Turn off *Square nearly right-angled walls* and convert again. |
| A door or window is missing | Insert it with the door, window or opening tool. |
| Lengths are wrong | Set the scale from a longer, clearly dimensioned distance; compare the residuals of several references. |
| A PDF converts badly | Turn off *Use the drawing's own lines* to trace the rendered page instead. |
| Export is disabled | The evaluation has ended; enter a license key. |
| The program closed unexpectedly | Start it again and accept recovery. `last-crash.txt` in `%APPDATA%\com.velqor.floorconvert` holds the version and code location, and no drawing data. |
| Blank window | Install or repair Microsoft Edge WebView2 Runtime. |
