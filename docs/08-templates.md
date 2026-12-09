# Built-in templates

These templates come with Quiver. Each one fills in the teams' names, colors, logos and the score from the Game tab by itself; the lists below are what you fill in for each graphic (its *fields*). Every template can be changed in the [designer](06-designing-graphics.md#changing-a-built-in-graphic).

Fields that hold a list take one item per line, like a ticker's items or a lineup's players. Some lines have parts, separated by commas: `23, Jordan Smith, Guard`.

**Player**, **Player spotlight** and **Starting lineup** can also fill themselves in from a team's roster spreadsheet, instead of being typed: see [Rosters from a spreadsheet](02-game-day.md#rosters-from-a-spreadsheet) and [Graphics from a roster](03-running-the-show.md#graphics-from-a-roster).

## Looks

A *look* is a set of graphics designed to go together. The templates on this page are the standard look. Four more looks each have a scorebug for every sport, a **Name and title** lower third and a **Matchup with score** full screen:

- **Slate**: flat charcoal, a tile in each team's color behind its logo, and tall, narrow lettering.
- **Glass**: rounded panels of smoked glass that glow with each team's color, the clock in its own panel between the teams, and wide lettering.
- **Edge**: slanted blades in full team colors, square-cut lettering and a bright volt-green accent.
- **Ivory**: a classic stacked box in the bottom-left corner, one team over the other, in ivory and navy with a tab of each team's color.

Pick a look's scorebug on the Game tab, under **Look**. When you change the sport, the scorebug changes to the new sport's scorebug in the same look. The lower thirds and full screens are in the Show tab's template picker with the others; their names start with the look's name, like **Slate name and title**.

Each look's scorebugs show the same things as the standard ones (below), drawn their own way: Glass outlines the batting team in gold, for example, and Ivory puts the teams one over the other with the clock beside them. Each look's **Name and title** has the fields **Name**, **Title** and **Accent color** (the home team's color unless you pick one), and its **Matchup with score** has the same fields as the standard one (see [Full screens](#full-screens)).

### Slate

![The Slate look: scorebugs, name and title, matchup with score](images/look-slate.png)

### Glass

![The Glass look: scorebugs, name and title, matchup with score](images/look-glass.png)

### Edge

![The Edge look: scorebugs, name and title, matchup with score](images/look-edge.png)

### Ivory

![The Ivory look: scorebugs, name and title, matchup with score](images/look-ivory.png)

## Scorebugs

![The scorebugs](images/templates-scorebugs.png)

Scorebugs have no fields: everything on them comes from the [Game tab](02-game-day.md), where you also pick which one to use (**Look**), where it sits and how big it is. These are the standard look's; the other [looks](#looks) have their own.

- **Basketball scorebug**: the teams in their colors with their logos (or their first letter), the scores, the period, the clock and the shot clock. With **Fouls** on, each team's fouls show under its name, with a **BONUS** marker. The caption rises from behind it.
- **Football scorebug**: the teams, scores, quarter and clock, with each team's timeouts left (three bars under the name) and a football next to the team with the ball. Next to the clock: the down and distance, with the ball's yard line. The play clock rises above the clock, and a flag shows a flashing **FLAG**.
- **Baseball scorebug** (baseball and softball): the away team first, then the home team, with an arrow by the team batting. Then the inning (▲ top, ▼ bottom), the bases (yellow when there's a runner), the count and the outs.

## Lower thirds

![The lower thirds](images/templates-lower-thirds.png)

All of them go on the **Lower third** layer and sit above the scorebug.

| Template | For | Fields |
| --- | --- | --- |
| **Clean** | A quiet name and title for anyone: a name on a dark panel, with a bar in a team color. | Name, Title, Color |
| **Headline** | A label over a headline, with a line of detail: *Up next*, *Breaking*, *Injury update*. | Label, Headline, Detail (the two teams, unless you type something), Label color |
| **Name and title** | A name with a title under it, with a stripe in the home team's color. | Name, Title, Stripe color |
| **Player** | A player, in their team's colors with the team logo: number, name, details and a stat. | Team, Number, Name, Details, Stat (or a player from a linked roster) |
| **Score update** | Both teams and the score in a corner box, with a label: *Halftime*, *Final*, *End of the 1st*. | Label, Label color |
| **Sponsor** | A sponsor's logo with a message and their website: *Brought to you by*. | Label, Logo, Message, Website or phone, Color |
| **Two people** | Two names side by side: your broadcast crew, two coaches, two captains. | First name, First role, Second name, Second role, Color |

## Full screens

![The full screens](images/templates-full-screens.png)

All of them go on the **Full screen** layer, in front of everything else. Records and the where-and-when line only show when they're filled in.

| Template | For | Fields |
| --- | --- | --- |
| **Matchup** | Before the game: the two teams side by side, with their records. | Heading, Where and when, Home record, Away record |
| **Matchup with score** | During or after the game: the two teams side by side with their logos, the live score between them, and a status line. The status follows the game (*2nd · 4:32*, *End of 2nd* when the clock reaches zero, *Top 5th*) until you type one, like *Halftime* or *Final*; empty it to follow the game again. | Heading, Status (says *From the game* until you type one), Home record, Away record, Where and when |
| **Player spotlight** | One player, big: photo, number, name, details and up to four stats. Player of the game, senior night. | Team, Photo, Number, Name, Details, Heading, Stats (*number, label*, one a line); the player can come from a linked roster |
| **Score card** | Both teams and the score, for halftime, the end of a period or the final. | Heading, Note |
| **Sponsor board** | Thank your sponsors: up to six logos on one screen, with a line for anyone who'd like to join them. | Title, Logos, Line at the bottom, Color |
| **Starting lineup** | A team's starters: number, name and position, up to 12. | Team, Title, Players (*number, name, position*, one a line, or a team's starters from a linked roster) |
| **Starting soon** | Before you start, or for a break: both teams, a heading and a countdown, over the whole picture. | Heading, Line under it, Countdown (count down minutes, count down to a time, or none), Minutes, Until (like 7:00 PM), When it reaches zero, Sponsor logos |
| **Talking points** | A numbered list that builds one point at a time: keys to the game, notes, a schedule (up to 6). | Title, Points (one a line), Color |
| **Team stats** | Both teams' numbers side by side, up to 8 stats. | Title, Stats (*name, home, away*, one a line) |

Countdowns count from when the graphic goes on air (or down to the time you type), and show the **When it reaches zero** text at the end.

## Tickers and corner bugs

![The tickers and corner bugs](images/templates-tickers-and-bugs.png)

| Template | For | Layer | Fields |
| --- | --- | --- | --- |
| **Ticker** | Scores, announcements and sponsors crawling along the bottom, with a label. | Ticker | Label, Items (one a line), Label color |
| **Headline flipper** | The same, one item at a time, flipping up to the next. | Ticker | Label, Items (one a line), Seconds each, Label color |
| **Clock and countdown** | A corner clock: count down minutes or to a time (until tip-off), count up, or the time of day. | Second bug | Label, Shows, Minutes, Until, When it reaches zero, Color |
| **Social media** | Your accounts, one after another in a corner. | Second bug | Accounts (*platform, handle*, one a line: `Instagram, @hornetsathletics`), Seconds each, Color |
| **Sponsor bug** | Sponsor logos in a corner, one after another. | Corner bug | Label, Logos, Seconds per logo |
| **Text bug** | A short word in a corner, with a pulsing dot: *LIVE*, *REPLAY*. | Second bug | Text, Dot color |

The sponsor templates start with sample logos that say *YOUR LOGO* and *SPONSOR*. In the editor, **Add pictures…** adds your sponsors' logos (the samples go away when you add your own), and **×** on a logo removes it.

Bugs on different layers can be on air together: a sponsor bug on the Corner bug layer next to a LIVE bug on the Second bug layer, say. To put two bugs on the same corner, move one with **Moved** in its editor.

Next: [Settings and troubleshooting](09-settings-and-troubleshooting.md).
