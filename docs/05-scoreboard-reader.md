# The scoreboard reader

The scoreboard reader watches the gym's (or the stadium's) scoreboard through a camera and reads the numbers off it, so the scorebug follows the real board without anyone pressing buttons. It reads the scores, the clock, the period and, depending on the sport, the shot clock, fouls, the down and distance, timeouts, or the inning, count and outs.

![The scoreboard reader with a box around each number](images/reader.png)

## What you need

Something that shows Quiver the scoreboard:

- A **camera** connected to the computer (a webcam, or a camera through a capture card), pointed at the scoreboard. On Windows, USB cameras and capture cards work, and so do Blackmagic Design cards with their *Desktop Video* driver.
  - **On a Mac**, the first time you pick a camera, macOS asks whether Quiver may use it. Click **Allow**. If you clicked **Don't Allow**, turn Quiver on in **System Settings → Privacy & Security → Camera**.
  - **On Windows**, if no cameras show up, open **Settings → Privacy & security → Camera** and turn on **Camera access** and **Let desktop apps access your camera**.
- An **NDI** source: a camera on your network, or a camera input from vMix.
- A **video file** of the scoreboard (a .mov or .mp4, or on Windows also .m4v, .wmv, .avi or .mkv). It's handy for setting up the boxes before the game, from a recording of last week's game.
- **ScoreSight** or another program that already reads the board and publishes the numbers (see [ScoreSight or a data feed](#scoresight-or-a-data-feed)).

The camera doesn't need to be good, but the numbers should be sharp and fill a reasonable part of the picture. Zoom in on the board, keep the camera still (a tripod or a clamp), and avoid glare across the digits.

## Setting it up

1. Click the **Scoreboard reader** tab.
2. Under **From**, pick where the video comes from: **Camera or capture card**, **NDI** or **Video file**, then pick the camera, the NDI source (**Refresh** looks for new ones) or the file (**Choose…**).
3. Turn on the switch at the top of that card (it says **Off**, then **Reading**). The video appears on the left.
4. Under **Numbers**, click the first number (**Home score**).
5. On the video, drag a box around the home score's digits. Make the box cover every digit the number can have (both digits of a score, even while it's still a single digit), with a little room around them.
6. Do the same for each number in the list. Numbers your scoreboard doesn't have can stay without a box.

Each box is labeled with its number and what the reader sees in it. Under **Numbers**, each number shows what it read and what went on air: *reads "42" → 42*. Drag a box to move it, or drag its corner to resize it. **Remove box** (below the list, with the number selected) removes it.

The numbers to box depend on the sport you picked on the Game tab:

| Sport | Numbers |
| --- | --- |
| Basketball | Home score, Away score, Game clock, Period, Shot clock, Home fouls, Away fouls |
| Football | Home score, Away score, Game clock, Quarter, Down, To go, Ball on, Play clock, Home timeouts, Away timeouts |
| Baseball and softball | Home runs, Away runs, Inning, Balls, Strikes, Outs |

## Kinds of digits

With a number selected, its box has two settings:

- **Digits**:
  - **Seven-segment** for the usual scoreboard digits made of seven bars (LED or light bulbs, red, amber or white). The reader checks which bars are lit, which is quick and reliable.
  - **Printed or matrix** for anything else: digits made of dots (an LED matrix), a video board, or printed numbers. These use the computer's built-in text recognition (Apple's on a Mac, and Windows' own on a PC).
- **Lean**: many scoreboards' digits slant a little. The reader measures the slant when you draw a box; **Detect** measures it again (after you move the box, say).

## Fine-tuning a box

The reader sets itself up for most boards. When a number still misreads, its box's **Picture** settings (with a seven-segment number selected) clean up the picture by hand before it's read:

- **Black level** and **White level**: anything as dark as the black level, or darker, counts as black; anything as bright as the white level, or brighter, counts as white. Raise the black level to drop a dim reflection, or lower the white level for a dim board.
- **Light or dark digits**: **Auto** works it out. **Light** is for digits that light up on a dark face (LED and bulb boards); **Dark** is for dark digits on a light face (LCD and printed boards).
- **Threshold**: where lit starts, from the board's face (0%) to its digits (100%). Leave **Auto** checked to have it worked out, or uncheck it and slide: higher leaves out more glow, lower picks up dim segments.
- **Erode** thins what's lit, which pulls apart digits that run together. **Dilate** thickens it, which joins up broken segments (bulbs with gaps between them).
- **Ignore glow from lit LEDs** (on to start with): a camera can show bright LEDs glowing past their segments, onto unlit segments and into the next digit. With this on, the reader leaves that glow out.

Changes apply straight away, without interrupting the video. **Back to automatic** puts the box's settings back the way they started.

To see the effect, turn on **Show what the reader sees** above the video. The video dims, and inside each box, white is what reads as lit and black is what doesn't. A clean box shows its digits in solid white with black gaps between them, and nothing lit between the digits.

## How a reading goes on air

The reader doesn't trust a single look. A changed score, foul count, period, down or inning must read the same twice in a row before it goes on air, which filters out a misread from someone walking past the board. A clock counting down is different: it goes on air at once, because it changes every second, but a jump in the clock (or a misread) has to read the same twice too.

While a change is waiting, the list says *(checking …)*.

**Readings a second** (on the right) is how often it looks. 5 to 10 is plenty for a clock; lower it on an older computer.

## Readings and buttons together

On the **Game** tab, **Where the numbers come from** lists every number, with a green light when it's coming from the scoreboard. Each number can be:

- **Auto**: the scoreboard's reading when there is one, and the buttons otherwise. If the reader stops seeing a number (someone's standing in front of the camera), the last good number stays on air.
- **Buttons**: the buttons only, whatever the board says. Use it for a number your board doesn't have or the reader keeps getting wrong.

You can use both: let the reader do the score and the clock while you click the fouls in by hand.

## ScoreSight or a data feed

If ScoreSight (or another program) is already reading the scoreboard, pick **ScoreSight or data feed** under **From**:

1. **Address**: where the numbers are published. ScoreSight's is `http://127.0.0.1:18099/xml`. Any XML or JSON feed works.
2. Below it, type the name each number has in the feed (ScoreSight uses the names you gave its boxes).

Readings ScoreSight marks as failed are skipped.

## Tips

- **Set up before the game** with a video of the board: record a minute of the scoreboard with the camera, pick **Video file**, and draw the boxes on that.
- **Check the readings during warmups**, when the clock is running and the scores are being tested.
- **Draw boxes snugly**: around the digits with a little margin, not around the whole panel with its labels.
- If a number keeps misreading, try the other **Digits** setting, or press **Detect** again. Then turn on **Show what the reader sees** and try its **Picture** settings (see [Fine-tuning a box](#fine-tuning-a-box)).
- If the board's LEDs glow on camera, turn the camera's exposure (or iris) down a little: the digits get crisper and read more reliably.
- Moved the camera? Move the boxes to match (drag them on the video).

Next: [Designing graphics](06-designing-graphics.md).
