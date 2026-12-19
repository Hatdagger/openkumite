# Fighter heights in Cross-fight

Check the public profile **and** the converted skeleton whenever a fighter,
costume, unit conversion or rig changes. Start with the publisher’s profile
for the specific title, form and character. Record the edition and link to
the manual page or archived profile. If a value is missing, record what you
checked. Keep an earlier or later title in its own column. Treat community
estimates as leads only.

## Reading the measurements

All measurements are in centimetres. The pack and name identify a picker
entry. **This game** includes regional editions of that game and identifies
the source edition below. **Other game** is context only. A dash means no
number was verified in that category. A link beside two dashes records a
source checked. PDF numbers count from the first page of the file.

**Pose** is the vertical distance from the average ankle joint to the head
joint on the first Cross-fight frame. A range gives the minimum and maximum
over costume choices. This excludes the soles and crown, and drops when a
fighter bends their knees. Use it to detect changes to the same rig. For
actual stature, inspect the standing body, footwear, hair, scale and bone
offsets together. Preserve the original proportions and check combat reach
before changing units. See [Fighter size](crossover.md#fighter-size).

The local pack check covered 357 entries and 725 costume choices across
ten games. Of these entries, 107 have a height from the same game, 36 have
a reference from another game only and 214 have no verified number. A
combined slot counts once even if only one character has a published figure.

## Soulcalibur II

The US PS2 disc stores the museum biographies in OLK 2/503, section zero.
The source column preserves the original feet and inches. The centimetre
column converts them at 2.54 cm per inch and rounds to one decimal place.
The [published profiles][sc2chars] and [PS2 transcription][sc2ps] provide
a cross-check. The localized values describe these profiles only.

Yoshimitsu has no stated number and Charade changes form. The disc has
no individual height record for Inferno, Lizardman, Assassin or Berserker.
Use their rig measurements for regression checks. Charade and Inferno
use the first borrowed style chosen at the start of a Cross-fight match.
The guest adapter uses the same skeleton across a fighter’s costumes.

| Pack | Picker | This game | Other game | Pose | Source checked |
| --- | --- | ---: | ---: | ---: | --- |
| `sc2` | MITSURUGI | 170.2 | — | 123.8 | 5'7", [PS2 profiles][sc2ps] |
| `sc2` | SEUNG MINA | 162.6 | — | 120.7 | 5'4", [Fighter profiles][sc2chars] |
| `sc2` | TAKI | 170.2 | — | 122.2 | 5'7", [Fighter profiles][sc2chars] |
| `sc2` | MAXI | 172.7 | — | 126.4 | 5'8", [Fighter profiles][sc2chars] |
| `sc2` | VOLDO | 182.9 | — | 136.3 | 6'0", [Fighter profiles][sc2chars] |
| `sc2` | SOPHITIA | 167.6 | — | 125.6 | 5'6", [Fighter profiles][sc2chars] |
| `sc2` | IVY | 177.8 | — | 149.0 | 5'10", [Fighter profiles][sc2chars] |
| `sc2` | KILIK | 167.6 | — | 128.0 | 5'6", [Fighter profiles][sc2chars] |
| `sc2` | XIANGHUA | 152.4 | — | 120.6 | 5'0", [Fighter profiles][sc2chars] |
| `sc2` | YOSHIMITSU | — | — | 130.1 | Unknown, [Fighter profiles][sc2chars] |
| `sc2` | NIGHTMARE | 167.6 | — | 130.3 | 5'6", [Fighter profiles][sc2chars] |
| `sc2` | ASTAROTH | 193.0 | — | 157.3 | 6'4", [Fighter profiles][sc2chars] |
| `sc2` | CERVANTES | 177.8 | — | 130.5 | 5'10", [Fighter profiles][sc2chars] |
| `sc2` | RAPHAEL | 177.8 | — | 141.3 | 5'10", [Fighter profiles][sc2chars] |
| `sc2` | TALIM | 142.2 | — | 119.6 | 4'8", [Fighter profiles][sc2chars] |
| `sc2` | CASSANDRA | 165.1 | — | 123.6 | 5'5", [Fighter profiles][sc2chars] |
| `sc2` | NECRID | 195.6 | — | 131.3 | 6'5", [Fighter profiles][sc2chars] |
| `sc2` | YUNSUNG | 175.3 | — | 134.3 | 5'9", [Fighter profiles][sc2chars] |
| `sc2` | CHARADE | — | — | 140.1 | Changes constantly, [Fighter profiles][sc2chars] |
| `sc2` | INFERNO | — | — | 129.8 | No profile, [PS2 manual][sc2us] |
| `sc2` | LIZARDMAN | — | — | 119.2 | No profile, [PS2 manual][sc2us] |
| `sc2` | ASSASSIN | — | — | 131.8 | No profile, [PS2 manual][sc2us] |
| `sc2` | BERSERKER | — | — | 144.8 | No profile, [PS2 manual][sc2us] |
| `sc2` | HEIHACHI | 177.8 | — | 128.6 | 5'10", [Fighter profiles][sc2chars] |


## Soulcalibur (Dreamcast)

No Soulcalibur profile has been checked yet: the **Other game** column
repeats the Soulcalibur II profile where there is one. Names are the
converter's working labels, still to be confirmed per fighter. The pose
is the first frame of the fighter's stance (`stance` in its move table,
read from the disc's `mot_Std_Kamae` action), or of its first motion
where no table was read. Edge Master and Inferno have no motions of their own:
each round they fight with another fighter's moves on their own skeleton, so
their pose is measured in the stance of the lender drawn before the first round. Each fighter's work should check its profile
and update its row.

The SC1 poses sit 3–4 cm under the SC2 ones because the stance is a deep
crouch, not because of the scale. Upright in the bind pose (1/16000 m per
unit), the same rigs measure 137–146 cm from ankle to head joint and stand
at or a little over their profile height from sole to crown: Seung Mina
174 cm with her hair, Taki 177 cm, Mitsurugi 183 cm, Xianghua 165 cm.

| Pack | Picker | This game | Other game | Pose | Source checked |
| --- | --- | ---: | ---: | ---: | --- |
| `sc1` | Mitsurugi | 170.2 | 170.2 | 121.3 | SC1 5'7", US Dreamcast in-game Museum profile (1ST_READ.BIN; the [US manual][sc1us] gives none); SC2 5'7", [PS2 profiles][sc2ps] |
| `sc1` | Seung Mina | 162.6 | 162.6 | 117.4 | 5'4", US Dreamcast in-game Museum profile (1ST_READ.BIN); the [US manual][sc1us] gives no heights; SC2 5'4", [Fighter profiles][sc2chars] |
| `sc1` | Taki | — | 170.2 | 118.1 | US Dreamcast in-game Museum profile (1ST_READ.BIN): weight only (117 lbs), no height; the [US manual][sc1us] gives none; SC2 5'7", [Fighter profiles][sc2chars] |
| `sc1` | Maxi | 172.7 | 172.7 | 113.5 | SC1 5'8", US Dreamcast in-game Museum profile (1ST_READ.BIN); SC2 5'8", [Fighter profiles][sc2chars] |
| `sc1` | Voldo | 182.9 | 182.9 | 92.4 | 6', US Dreamcast in-game Museum profile (1ST_READ.BIN); the [US manual][sc1us] gives no heights; SC2 6'0", [Fighter profiles][sc2chars]. His stance is a hunched crouch, hence the lowest pose |
| `sc1` | Sophitia | 167.6 | 167.6 | 124.1 | SC1 5'6", US Dreamcast in-game Museum profile (1ST_READ.BIN); SC2 5'6", [Fighter profiles][sc2chars] |
| `sc1` | Siegfried | 165.1 | — | 132.4 | SC1 5'5", US Dreamcast in-game Museum profile (1ST_READ.BIN); not in SC2 (Nightmare is), [PS2 manual][sc2us] |
| `sc1` | Rock | 175.3 | — | 128.2 | SC1 5'9", US Dreamcast in-game Museum profile (1ST_READ.BIN); no SC2 profile, [PS2 manual][sc2us] |
| `sc1` | Hwangseong | 170.2 | — | 132.0 | SC1 5'7", US Dreamcast in-game Museum profile (1ST_READ.BIN, "Hwang Sung Kyung"); not in SC2, [PS2 manual][sc2us] |
| `sc1` | Ivy | 177.8 | 177.8 | 142.9 | SC1 5'10", US Dreamcast in-game Museum profile (1ST_READ.BIN); SC2 5'10", [Fighter profiles][sc2chars] |
| `sc1` | Kilik | 167.6 | 167.6 | 122.1 | SC1 5'6", US Dreamcast in-game Museum profile (1ST_READ.BIN); SC2 5'6", [Fighter profiles][sc2chars] |
| `sc1` | Xianghua | 152.4 | 152.4 | 118.9 | SC1 5'0", US Dreamcast in-game Museum profile (1ST_READ.BIN); SC2 5'0", [Fighter profiles][sc2chars] |
| `sc1` | Lizardman | 180.3 | — | 126.5 | SC1 5'11", US Dreamcast in-game Museum profile (1ST_READ.BIN); no SC2 profile, [PS2 manual][sc2us] |
| `sc1` | Yoshimitsu | 170.2 | — | 127.8 | SC1 5'7", US Dreamcast in-game Museum profile (1ST_READ.BIN); no SC2 profile, [PS2 manual][sc2us] |
| `sc1` | Edge Master | 175.3 | — | 114.6 | SC1 5'9", US Dreamcast in-game Museum profile (1ST_READ.BIN, "The Master of Blades", Height pointer 0x134734); pose in Maxi's stance (his lender varies by round); no SC2 profile, [PS2 manual][sc2us] |
| `sc1` | Nightmare | 167.6 | 167.6 | 132.4 | SC1 5'6", US Dreamcast in-game Museum profile (1ST_READ.BIN, "Azure Nightmare"); SC2 5'6", [Fighter profiles][sc2chars] |
| `sc1` | Astaroth | 193.0 | 193.0 | 144.6 | SC1 6'4", US Dreamcast in-game Museum profile (1ST_READ.BIN, Giant Ax "Kulutues"); SC2 6'4", [Fighter profiles][sc2chars] |
| `sc1` | Inferno | — | — | 130.3 | SC1 "Height: Unknown", US Dreamcast in-game Museum profile (1ST_READ.BIN, "The Hellfire of Despair", pointer table 0x135060); pose in Taki's stance (his lender varies by round; rest pose 155.7); SC2 has no profile either, [PS2 manual][sc2us] |
| `sc1` | Cervantes | 177.8 | 177.8 | 131.4 | SC1 5'10", US Dreamcast in-game Museum profile (1ST_READ.BIN); SC2 5'10", [Fighter profiles][sc2chars] |

[sc1us]: https://archive.org/download/SEGADreamcastManuals_201812/Soul%20Calibur%20%28USA%29_text.pdf
[sc2us]: https://www.videogamemanual.com/PS2/Soul%20Calibur%20II%20%28USA%29.pdf
[sc2chars]: https://www.gamespot.com/articles/soul-calibur-ii-fighter-profiles/1100-6071848/
[sc2ps]: https://gamefaqs.gamespot.com/ps2/471044-soulcalibur2/faqs/25662

## Tobal 2

The Japanese PlayStation manual lists heights for the ten starting fighters
in the 身長 field. The game spells their names differently in some releases.
The table uses the English v1.01b picker labels. The [boss spread][tb21]
and [secret fighter page][tb22] give no verified height for the extra
slots. The [manual][tbmanual] has no individual measurements for the
185 Quest entries. The pack keeps its own proportions at 1,000 motion
units per metre.

The first 15 entries use the same ankle-to-head test as the other games.
For **DOG** through **BERSERKER**, **Pose** is the vertical extent of the
entire posed mesh, including wings and equipment. Drones, worms and
other nonhuman rigs lack comparable anatomical landmarks. These
measurements check for changes to the converted model and its pose.

| Pack | Picker | This game | Other game | Pose | Source checked |
| --- | --- | ---: | ---: | ---: | --- |
| `tobal2` | CHUJI | 175 | — | 118.1 | [PS1 pp. 20–21][tb11] |
| `tobal2` | EPON | 165 | — | 119.5 | [PS1 pp. 22–23][tb12] |
| `tobal2` | OLIEMS | 198 | — | 140.7 | [PS1 pp. 24–25][tb13] |
| `tobal2` | HOM | 180 | — | 117.5 | [PS1 pp. 26–27][tb14] |
| `tobal2` | FEI | 161 | — | 111.2 | [PS1 pp. 28–29][tb15] |
| `tobal2` | MARY | 189 | — | 133.3 | [PS1 pp. 32–33][tb17] |
| `tobal2` | ILL | 201 | — | 142.8 | [PS1 pp. 30–31][tb16] |
| `tobal2` | GREN | 175 | — | 122.5 | [PS1 pp. 34–35][tb18] |
| `tobal2` | DOCTOR V | 202 | — | 134.6 | [PS1 pp. 38–39][tb20] |
| `tobal2` | CHACO | 174 | — | 130.1 | [PS1 pp. 36–37][tb19] |
| `tobal2` | MUFU | — | — | 117.4 | [PS1 pp. 40–41][tb21] |
| `tobal2` | UDAN | — | — | 112.7 | [PS1 pp. 40–41][tb21] |
| `tobal2` | NORK | — | — | 177.8 | [PS1 pp. 40–41][tb21] |
| `tobal2` | MARK | — | — | 127.0 | [PS1 pp. 42–43][tb22] |
| `tobal2` | MARK2 | — | — | 140.9 | [PS1 pp. 42–43][tb22] |
| `tobal2` | DOG | — | — | 106.5 | [PS1 manual][tbmanual] |
| `tobal2` | BROWN LIZARD | — | — | 76.3 | [PS1 manual][tbmanual] |
| `tobal2` | WYVERN | — | — | 477.2 | [PS1 manual][tbmanual] |
| `tobal2` | DEINO | — | — | 121.7 | [PS1 manual][tbmanual] |
| `tobal2` | COUGAR | — | — | 113.6 | [PS1 manual][tbmanual] |
| `tobal2` | SHOPKEEPER | — | — | 184.3 | [PS1 manual][tbmanual] |
| `tobal2` | BROWN APE | — | — | 160.3 | [PS1 manual][tbmanual] |
| `tobal2` | SKELETON | — | — | 175.5 | [PS1 manual][tbmanual] |
| `tobal2` | SILVER WIZARD | — | — | 235.9 | [PS1 manual][tbmanual] |
| `tobal2` | CHOCOBO | — | — | 132.2 | [PS1 manual][tbmanual] |
| `tobal2` | SILVER GOREM | — | — | 176.4 | [PS1 manual][tbmanual] |
| `tobal2` | AZURITE GOREM | — | — | 175.7 | [PS1 manual][tbmanual] |
| `tobal2` | BRONZE GOREM | — | — | 176.8 | [PS1 manual][tbmanual] |
| `tobal2` | MONO EYE | — | — | 175.0 | [PS1 manual][tbmanual] |
| `tobal2` | WRAITH | — | — | 171.6 | [PS1 manual][tbmanual] |
| `tobal2` | WHITE FERRET | — | — | 165.5 | [PS1 manual][tbmanual] |
| `tobal2` | THIN MAN | — | — | 168.7 | [PS1 manual][tbmanual] |
| `tobal2` | ZIRCON GOREM | — | — | 176.4 | [PS1 manual][tbmanual] |
| `tobal2` | HOUND | — | — | 122.5 | [PS1 manual][tbmanual] |
| `tobal2` | NEBAK | — | — | 140.0 | [PS1 manual][tbmanual] |
| `tobal2` | RED ZEPPEL | — | — | 223.5 | [PS1 manual][tbmanual] |
| `tobal2` | ZOMBIE | — | — | 126.2 | [PS1 manual][tbmanual] |
| `tobal2` | DRAGON PUPPY | — | — | 92.7 | [PS1 manual][tbmanual] |
| `tobal2` | TATEGAMI | — | — | 111.3 | [PS1 manual][tbmanual] |
| `tobal2` | MAD PLANT | — | — | 206.5 | [PS1 manual][tbmanual] |
| `tobal2` | LICH | — | — | 183.1 | [PS1 manual][tbmanual] |
| `tobal2` | RIPPER | — | — | 169.5 | [PS1 manual][tbmanual] |
| `tobal2` | TOTEM 1ST | — | — | 99.4 | [PS1 manual][tbmanual] |
| `tobal2` | TOTEM 2ND | — | — | 68.6 | [PS1 manual][tbmanual] |
| `tobal2` | TOTEM 3RD | — | — | 103.8 | [PS1 manual][tbmanual] |
| `tobal2` | MUJAKI | — | — | 183.8 | [PS1 manual][tbmanual] |
| `tobal2` | PHANTOM | — | — | 159.7 | [PS1 manual][tbmanual] |
| `tobal2` | AXE BEAK | — | — | 133.5 | [PS1 manual][tbmanual] |
| `tobal2` | BLUE EMU | — | — | 133.5 | [PS1 manual][tbmanual] |
| `tobal2` | COCKATRICE | — | — | 285.0 | [PS1 manual][tbmanual] |
| `tobal2` | BLUE JELLY | — | — | 174.3 | [PS1 manual][tbmanual] |
| `tobal2` | TIE TAMPER LD | — | — | 167.5 | [PS1 manual][tbmanual] |
| `tobal2` | BEAR | — | — | 161.5 | [PS1 manual][tbmanual] |
| `tobal2` | OWL BEAR | — | — | 173.6 | [PS1 manual][tbmanual] |
| `tobal2` | RED JELLY | — | — | 144.8 | [PS1 manual][tbmanual] |
| `tobal2` | GREEN JELLY | — | — | 153.6 | [PS1 manual][tbmanual] |
| `tobal2` | YELLOW JELLY | — | — | 155.9 | [PS1 manual][tbmanual] |
| `tobal2` | EXECUTER | — | — | 169.2 | [PS1 manual][tbmanual] |
| `tobal2` | PUNK HEAD | — | — | 139.5 | [PS1 manual][tbmanual] |
| `tobal2` | BLIND BEAST | — | — | 163.5 | [PS1 manual][tbmanual] |
| `tobal2` | DEEP BLUE | — | — | 148.7 | [PS1 manual][tbmanual] |
| `tobal2` | STAR | — | — | 179.1 | [PS1 manual][tbmanual] |
| `tobal2` | BLUE STAR | — | — | 179.1 | [PS1 manual][tbmanual] |
| `tobal2` | RED STAR | — | — | 179.1 | [PS1 manual][tbmanual] |
| `tobal2` | GREEN STAR | — | — | 179.1 | [PS1 manual][tbmanual] |
| `tobal2` | BLACK STAR | — | — | 179.1 | [PS1 manual][tbmanual] |
| `tobal2` | GRAY GHOUL | — | — | 135.6 | [PS1 manual][tbmanual] |
| `tobal2` | GREEN GHOUL | — | — | 135.6 | [PS1 manual][tbmanual] |
| `tobal2` | BLUE SKELETON | — | — | 175.5 | [PS1 manual][tbmanual] |
| `tobal2` | WIGHT | — | — | 123.5 | [PS1 manual][tbmanual] |
| `tobal2` | IKKAKU | — | — | 106.9 | [PS1 manual][tbmanual] |
| `tobal2` | BLACK DOG | — | — | 107.8 | [PS1 manual][tbmanual] |
| `tobal2` | GRELL | — | — | 165.1 | [PS1 manual][tbmanual] |
| `tobal2` | PENGUIN | — | — | 173.4 | [PS1 manual][tbmanual] |
| `tobal2` | GRIMLOCK | — | — | 131.7 | [PS1 manual][tbmanual] |
| `tobal2` | KNOCKER | — | — | 144.9 | [PS1 manual][tbmanual] |
| `tobal2` | RED CAP | — | — | 156.6 | [PS1 manual][tbmanual] |
| `tobal2` | JAKI | — | — | 183.9 | [PS1 manual][tbmanual] |
| `tobal2` | DARK ELF | — | — | 168.8 | [PS1 manual][tbmanual] |
| `tobal2` | RED CREST | — | — | 134.5 | [PS1 manual][tbmanual] |
| `tobal2` | GRAY MOUSE | — | — | 172.0 | [PS1 manual][tbmanual] |
| `tobal2` | WHITE MOUSE | — | — | 172.0 | [PS1 manual][tbmanual] |
| `tobal2` | BROWN MOUSE | — | — | 172.0 | [PS1 manual][tbmanual] |
| `tobal2` | BLACK MOUSE | — | — | 172.0 | [PS1 manual][tbmanual] |
| `tobal2` | FATHER | — | — | 198.8 | [PS1 manual][tbmanual] |
| `tobal2` | GREEN LIZARD | — | — | 67.7 | [PS1 manual][tbmanual] |
| `tobal2` | GRAY LIZARD | — | — | 79.8 | [PS1 manual][tbmanual] |
| `tobal2` | BATTLE EMU | — | — | 140.2 | [PS1 manual][tbmanual] |
| `tobal2` | GAZE EYE | — | — | 170.5 | [PS1 manual][tbmanual] |
| `tobal2` | SMALL HELM | — | — | 175.1 | [PS1 manual][tbmanual] |
| `tobal2` | VIOLET WORM | — | — | 99.9 | [PS1 manual][tbmanual] |
| `tobal2` | REPAIR DROID | — | — | 171.9 | [PS1 manual][tbmanual] |
| `tobal2` | PATROL DRONE | — | — | 67.4 | [PS1 manual][tbmanual] |
| `tobal2` | ALIEN'S COCOON | — | — | 50.2 | [PS1 manual][tbmanual] |
| `tobal2` | ATTACKER | — | — | 152.9 | [PS1 manual][tbmanual] |
| `tobal2` | HAMMER HEAD | — | — | 111.9 | [PS1 manual][tbmanual] |
| `tobal2` | DUAL HAMMER | — | — | 118.3 | [PS1 manual][tbmanual] |
| `tobal2` | GREAT HAMMER | — | — | 118.8 | [PS1 manual][tbmanual] |
| `tobal2` | CARRIER | — | — | 134.5 | [PS1 manual][tbmanual] |
| `tobal2` | EMPTY CARRIER | — | — | 132.7 | [PS1 manual][tbmanual] |
| `tobal2` | HEAVY ATTACKER | — | — | 267.4 | [PS1 manual][tbmanual] |
| `tobal2` | M1 DROID | — | — | 179.3 | [PS1 manual][tbmanual] |
| `tobal2` | POWER CARRIER | — | — | 161.0 | [PS1 manual][tbmanual] |
| `tobal2` | RED ATTACKER | — | — | 152.9 | [PS1 manual][tbmanual] |
| `tobal2` | THOR'S HAMMER | — | — | 146.3 | [PS1 manual][tbmanual] |
| `tobal2` | GAE BOLG | — | — | 146.3 | [PS1 manual][tbmanual] |
| `tobal2` | GIGA PILE | — | — | 146.3 | [PS1 manual][tbmanual] |
| `tobal2` | PILE DRIVER | — | — | 112.0 | [PS1 manual][tbmanual] |
| `tobal2` | BROWN MOLE | — | — | 182.9 | [PS1 manual][tbmanual] |
| `tobal2` | GRAY MOLE | — | — | 182.9 | [PS1 manual][tbmanual] |
| `tobal2` | RED FROG | — | — | 207.0 | [PS1 manual][tbmanual] |
| `tobal2` | GREEN FROG | — | — | 207.0 | [PS1 manual][tbmanual] |
| `tobal2` | YELLOW FROG | — | — | 207.0 | [PS1 manual][tbmanual] |
| `tobal2` | GRAY FROG | — | — | 207.0 | [PS1 manual][tbmanual] |
| `tobal2` | GREEN MAN | — | — | 127.7 | [PS1 manual][tbmanual] |
| `tobal2` | LASER DRONE | — | — | 83.5 | [PS1 manual][tbmanual] |
| `tobal2` | VORTEX SHELL | — | — | 118.0 | [PS1 manual][tbmanual] |
| `tobal2` | GHARBI | — | — | 94.2 | [PS1 manual][tbmanual] |
| `tobal2` | FROST BEAR | — | — | 161.5 | [PS1 manual][tbmanual] |
| `tobal2` | PURPLE BEAR | — | — | 161.5 | [PS1 manual][tbmanual] |
| `tobal2` | DARK THING | — | — | 174.3 | [PS1 manual][tbmanual] |
| `tobal2` | SILVER APE | — | — | 137.7 | [PS1 manual][tbmanual] |
| `tobal2` | GOLD APE | — | — | 165.6 | [PS1 manual][tbmanual] |
| `tobal2` | COELOPHYSIS | — | — | 110.5 | [PS1 manual][tbmanual] |
| `tobal2` | STRUTHIOMIMUS | — | — | 113.7 | [PS1 manual][tbmanual] |
| `tobal2` | DAGGER TAIL | — | — | 149.4 | [PS1 manual][tbmanual] |
| `tobal2` | SHILPHID | — | — | 158.2 | [PS1 manual][tbmanual] |
| `tobal2` | DRYAD | — | — | 157.5 | [PS1 manual][tbmanual] |
| `tobal2` | BIG HAND | — | — | 136.5 | [PS1 manual][tbmanual] |
| `tobal2` | SNAKY HEAD | — | — | 142.5 | [PS1 manual][tbmanual] |
| `tobal2` | BISHOP | — | — | 131.9 | [PS1 manual][tbmanual] |
| `tobal2` | UNDINE | — | — | 158.1 | [PS1 manual][tbmanual] |
| `tobal2` | WATER DEVIL | — | — | 146.5 | [PS1 manual][tbmanual] |
| `tobal2` | TIE TAMPER | — | — | 167.5 | [PS1 manual][tbmanual] |
| `tobal2` | GIGA HAMMER | — | — | 146.3 | [PS1 manual][tbmanual] |
| `tobal2` | GRAVEL CARRIER | — | — | 134.5 | [PS1 manual][tbmanual] |
| `tobal2` | POWER CARRIER2 | — | — | 161.0 | [PS1 manual][tbmanual] |
| `tobal2` | BLACK FERRET | — | — | 165.5 | [PS1 manual][tbmanual] |
| `tobal2` | DUAL PILE | — | — | 118.2 | [PS1 manual][tbmanual] |
| `tobal2` | SEEKER | — | — | 175.5 | [PS1 manual][tbmanual] |
| `tobal2` | ANALYZER | — | — | 187.6 | [PS1 manual][tbmanual] |
| `tobal2` | D PURPLE | — | — | 223.5 | [PS1 manual][tbmanual] |
| `tobal2` | FEELER | — | — | 167.9 | [PS1 manual][tbmanual] |
| `tobal2` | DARK FEELER | — | — | 144.3 | [PS1 manual][tbmanual] |
| `tobal2` | RED SPIKE | — | — | 158.7 | [PS1 manual][tbmanual] |
| `tobal2` | ROCK BREAKER | — | — | 152.9 | [PS1 manual][tbmanual] |
| `tobal2` | LODE HAMMER | — | — | 111.9 | [PS1 manual][tbmanual] |
| `tobal2` | CARRIER LDE | — | — | 132.7 | [PS1 manual][tbmanual] |
| `tobal2` | POWER HAMMER | — | — | 119.0 | [PS1 manual][tbmanual] |
| `tobal2` | BLACK WORM | — | — | 125.0 | [PS1 manual][tbmanual] |
| `tobal2` | BLACK CHOCOBO | — | — | 132.2 | [PS1 manual][tbmanual] |
| `tobal2` | WHITE DOG | — | — | 106.5 | [PS1 manual][tbmanual] |
| `tobal2` | OHMA | — | — | 201.5 | [PS1 manual][tbmanual] |
| `tobal2` | OHMA2 | — | — | 190.6 | [PS1 manual][tbmanual] |
| `tobal2` | TRIX | — | — | 177.5 | [PS1 manual][tbmanual] |
| `tobal2` | SUPER TRIX | — | — | 190.6 | [PS1 manual][tbmanual] |
| `tobal2` | WISEMAN | — | — | 200.2 | [PS1 manual][tbmanual] |
| `tobal2` | PRIEST | — | — | 209.6 | [PS1 manual][tbmanual] |
| `tobal2` | MINER BOSS | — | — | 192.4 | [PS1 manual][tbmanual] |
| `tobal2` | WORKER | — | — | 184.9 | [PS1 manual][tbmanual] |
| `tobal2` | INN MASTER | — | — | 189.8 | [PS1 manual][tbmanual] |
| `tobal2` | GATE KEEPER | — | — | 189.1 | [PS1 manual][tbmanual] |
| `tobal2` | ELDER | — | — | 185.1 | [PS1 manual][tbmanual] |
| `tobal2` | ARCHAEOLOGIST | — | — | 186.9 | [PS1 manual][tbmanual] |
| `tobal2` | WIZARD PHANTOM | — | — | 170.4 | [PS1 manual][tbmanual] |
| `tobal2` | TAXIM | — | — | 123.5 | [PS1 manual][tbmanual] |
| `tobal2` | GHOST | — | — | 159.7 | [PS1 manual][tbmanual] |
| `tobal2` | BLIND MASTER | — | — | 187.3 | [PS1 manual][tbmanual] |
| `tobal2` | VIOLET PENGUIN | — | — | 204.1 | [PS1 manual][tbmanual] |
| `tobal2` | ANCIANT HORN | — | — | 188.6 | [PS1 manual][tbmanual] |
| `tobal2` | DUAL HORN | — | — | 188.6 | [PS1 manual][tbmanual] |
| `tobal2` | TRI HORN | — | — | 188.6 | [PS1 manual][tbmanual] |
| `tobal2` | SPIKE SHIELD | — | — | 239.8 | [PS1 manual][tbmanual] |
| `tobal2` | BROWN FERRET | — | — | 165.5 | [PS1 manual][tbmanual] |
| `tobal2` | MOHICAN PENGUIN | — | — | 199.6 | [PS1 manual][tbmanual] |
| `tobal2` | ORC | — | — | 135.3 | [PS1 manual][tbmanual] |
| `tobal2` | DARK ORC | — | — | 135.3 | [PS1 manual][tbmanual] |
| `tobal2` | ORC GUARD | — | — | 138.0 | [PS1 manual][tbmanual] |
| `tobal2` | SILVER EMU | — | — | 140.2 | [PS1 manual][tbmanual] |
| `tobal2` | BLUE LIZARD | — | — | 76.1 | [PS1 manual][tbmanual] |
| `tobal2` | KILLER APE | — | — | 157.2 | [PS1 manual][tbmanual] |
| `tobal2` | VIOLET DEVIL | — | — | 160.5 | [PS1 manual][tbmanual] |
| `tobal2` | KASYABO | — | — | 183.8 | [PS1 manual][tbmanual] |
| `tobal2` | JOKER | — | — | 178.8 | [PS1 manual][tbmanual] |
| `tobal2` | PSYCHO CHUJI | — | — | 172.6 | [PS1 manual][tbmanual] |
| `tobal2` | PSYCHO EPON | — | — | 177.5 | [PS1 manual][tbmanual] |
| `tobal2` | PSYCHO OLIEMS | — | — | 193.1 | [PS1 manual][tbmanual] |
| `tobal2` | PSYCHO ILL | — | — | 181.5 | [PS1 manual][tbmanual] |
| `tobal2` | PSYCHO MARY | — | — | 181.9 | [PS1 manual][tbmanual] |
| `tobal2` | PSYCHO FEI | — | — | 169.5 | [PS1 manual][tbmanual] |
| `tobal2` | PSYCHO HOM | — | — | 164.1 | [PS1 manual][tbmanual] |
| `tobal2` | PSYCHO GREN | — | — | 174.1 | [PS1 manual][tbmanual] |
| `tobal2` | PSYCHO DOCTOR V | — | — | 185.8 | [PS1 manual][tbmanual] |
| `tobal2` | PSYCHO CHACO | — | — | 170.6 | [PS1 manual][tbmanual] |
| `tobal2` | BLACK ATTACKER | — | — | 152.9 | [PS1 manual][tbmanual] |
| `tobal2` | BOX MAN | — | — | 152.6 | [PS1 manual][tbmanual] |
| `tobal2` | PUPPET | — | — | 173.2 | [PS1 manual][tbmanual] |
| `tobal2` | SPECTER | — | — | 208.4 | [PS1 manual][tbmanual] |
| `tobal2` | LOADER | — | — | 173.1 | [PS1 manual][tbmanual] |
| `tobal2` | BERSERKER | — | — | 169.5 | [PS1 manual][tbmanual] |

[tbmanual]: https://psinstructionmanual.com/tobal2/
[tb11]: https://psinstructionmanual.com/wp-content/uploads/2025/02/tobal2_011.jpg
[tb12]: https://psinstructionmanual.com/wp-content/uploads/2025/02/tobal2_012.jpg
[tb13]: https://psinstructionmanual.com/wp-content/uploads/2025/02/tobal2_013.jpg
[tb14]: https://psinstructionmanual.com/wp-content/uploads/2025/02/tobal2_014.jpg
[tb15]: https://psinstructionmanual.com/wp-content/uploads/2025/02/tobal2_015.jpg
[tb16]: https://psinstructionmanual.com/wp-content/uploads/2025/02/tobal2_016.jpg
[tb17]: https://psinstructionmanual.com/wp-content/uploads/2025/02/tobal2_017.jpg
[tb18]: https://psinstructionmanual.com/wp-content/uploads/2025/02/tobal2_018.jpg
[tb19]: https://psinstructionmanual.com/wp-content/uploads/2025/02/tobal2_019.jpg
[tb20]: https://psinstructionmanual.com/wp-content/uploads/2025/02/tobal2_020.jpg
[tb21]: https://psinstructionmanual.com/wp-content/uploads/2025/02/tobal2_021.jpg
[tb22]: https://psinstructionmanual.com/wp-content/uploads/2025/02/tobal2_022.jpg

## Bloody Roar

The picker imports four PS1 fighters. Eighting’s character pages and the US
manual give biographies without height figures. Uriko here is the first
game’s boss. A profile for the later half-beast does not describe this rig.

| Pack | Picker | This game | Other game | Pose | Source checked |
| --- | --- | ---: | ---: | ---: | --- |
| `br1` | Mitsuko | — | — | 118.9 | [Eighting][mitsuko] and [BR1 PDF 20][br120] |
| `br1` | Fox | — | — | 128.1 | [Eighting][fox] and [BR1 PDF 28][br128] (Hans Taubemann) |
| `br1` | Greg | — | — | 129.9 | [Eighting][greg] and [BR1 PDF 26][br126] |
| `br1` | Uriko | — | — | 129.5 | [BR1 PDF 14][br114] onwards, boss omitted |

## Bloody Roar II

The [US manual, PDF pages 11–15][br2] and [Eighting’s move lists][eighting]
give no heights for the eleven fighters. The last column links to Hudson’s
BR3 profiles for the returning cast. The ages and models can change between
games. Shina appears as Marvel on the Japanese site.

| Pack | Picker | This game | Other game | Pose | Source checked |
| --- | --- | ---: | ---: | ---: | --- |
| `br2` | Yugo | — | 177 | 134.7 | [BR3 Yugo][br3-yugo] |
| `br2` | Alice | — | 158 | 121.4 | [BR3 Alice][br3-alice] |
| `br2` | Long | — | 179 | 122.8 | [BR3 Long][br3-long] |
| `br2` | Uriko | — | 150 | 110.1 | [BR3 Uriko][br3-uriko] |
| `br2` | Shina | — | 167 | 127.9–128.8 | [BR3 Marvel][br3-marvel] |
| `br2` | Busuzima | — | 191 | 134.7 | [BR3 Busuzima][br3-busu] |
| `br2` | Bakuryu | — | 155 | 128.6 | [BR3 Bakuryu][br3-baku] |
| `br2` | Jenny | — | 170 | 137.5 | [BR3 Jenny][br3-jenny] |
| `br2` | Stun | — | 186 | 132.8 | [BR3 Stun][br3-stun] |
| `br2` | Gado | — | 194 | 148.6 | [BR3 Gado][br3-gado] |
| `br2` | Shenlong | — | 179 | 124.3 | [BR3 Shenlong][br3-shen] |

## Bloody Roar 3

Hudson’s [Japanese character index][hudson] lists all fourteen. Each link
below opens an archived publisher profile. Read 身長 (height) or, for Kohryu,
全高 (overall height). These figures describe the base form. The site does
not give separate heights for transformed models.

| Pack | Picker | This game | Other game | Pose | Source checked |
| --- | --- | ---: | ---: | ---: | --- |
| `br3` | Alice | 158 | — | 118.8 | [BR3 Alice][br3-alice] |
| `br3` | Bakuryu | 155 | — | 124.5–126.3 | [BR3 Bakuryu][br3-baku] |
| `br3` | Busuzima | 191 | — | 126.2 | [BR3 Busuzima][br3-busu] |
| `br3` | Gado | 194 | — | 154.5 | [BR3 Gado][br3-gado] |
| `br3` | Jenny | 170 | — | 137.4 | [BR3 Jenny][br3-jenny] |
| `br3` | Long | 179 | — | 127.9 | [BR3 Long][br3-long] |
| `br3` | Shina | 167 | — | 131.5 | [BR3 Marvel][br3-marvel] |
| `br3` | Kohryu | 155 | — | 121.1 | [BR3 Kohryu][br3-kohryu] (1,550 mm) |
| `br3` | Shenlong | 179 | — | 128.6 | [BR3 Shenlong][br3-shen] |
| `br3` | Xion | 173 | — | 141.4 | [BR3 Xion][br3-xion] |
| `br3` | Stun | 186 | — | 138.4 | [BR3 Stun][br3-stun] |
| `br3` | Uriko | 150 | — | 110.5 | [BR3 Uriko][br3-uriko] |
| `br3` | Uranus | 165 | — | 134.2 | [BR3 Uranus][br3-uranus] |
| `br3` | Yugo | 177 | — | 138.3 | [BR3 Yugo][br3-yugo] |

### Standing Bloody Roar meshes

The following spans include hair, footwear and accessories. They use the
highest and lowest POSITION values across primitives of the first mesh in
the default human GLB, before animation. BR1 and BR3 already use metres.
Multiply BR2’s exported span by 300/256 to get arena metres. This is a
separate check on the PS1 unit conversion. For example, Jenny’s two meshes
differ by about 3 mm. Both exceed her published height of 170 cm.

| Fighter | BR1 | BR2 | BR3 |
| --- | ---: | ---: | ---: |
| Mitsuko | 175.8 | — | — |
| Fox | 171.9 | — | — |
| Greg | 187.9 | — | — |
| Uriko (boss) | 180.1 | — | — |
| Alice | — | 170.7 | 170.8 |
| Bakuryu | — | 168.0 | 171.9 |
| Busuzima | — | 211.7 | 202.6 |
| Gado | — | 202.7 | 201.5 |
| Jenny | — | 180.9 | 180.6 |
| Long | — | 182.0 | 185.0 |
| Shina | — | 171.5 | 180.2 |
| Kohryu | — | — | 170.7 |
| Shenlong | — | 182.0 | 185.3 |
| Xion | — | — | 178.7 |
| Stun | — | 189.1 | 200.0 |
| Uriko | — | 157.4 | 156.4 |
| Uranus | — | — | 176.2 |
| Yugo | — | 185.5 | 188.2 |

## Virtua Fighter 4 Evolution

Sega’s US PS2 manual uses the heading *Stature*. Its character section
covers fifteen fighters and omits Dural.

| Pack | Picker | This game | Other game | Pose | Source checked |
| --- | --- | ---: | ---: | ---: | --- |
| `vf4` | Akira Yuki | 180 | — | 124.6 | [Evo PDF 13][vf413] |
| `vf4` | Sarah Bryant | 173 | — | 125.3 | [Evo PDF 19][vf419] |
| `vf4` | Lau Chan | 172 | — | 119.5 | [Evo PDF 15][vf415] |
| `vf4` | Shun Di | 164 | — | 117.8 | [Evo PDF 21][vf421] |
| `vf4` | Jeffry McWild | 183 | — | 130.7 | [Evo PDF 17][vf417] |
| `vf4` | Pai Chan | 166 | — | 119.8 | [Evo PDF 14][vf414] |
| `vf4` | Jacky Bryant | 182 | — | 122.4 | [Evo PDF 20][vf420] |
| `vf4` | Kage-Maru | 178 | — | 113.7 | [Evo PDF 18][vf418] |
| `vf4` | Lion Rafale | 171 | — | 100.2 | [Evo PDF 22][vf422] |
| `vf4` | Wolf Hawkfield | 181 | — | 128.2 | [Evo PDF 16][vf416] |
| `vf4` | Aoi Umenokoji | 162 | — | 118.8 | [Evo PDF 23][vf423] |
| `vf4` | Lei-Fei | 175 | — | 117.9 | [Evo PDF 24][vf424] |
| `vf4` | Vanessa Lewis | 175 | — | 126.8 | [Evo PDF 25][vf425] |
| `vf4` | Goh Hinogami | 175 | — | 123.8 | [Evo PDF 26][vf426] |
| `vf4` | Brad Burns | 175 | — | 127.5 | [Evo PDF 27][vf427] |
| `vf4` | Dural | — | — | 134.7 | [Evo PDF 27][vf427] ends with Brad |

## Dead or Alive 2 Hardcore

Tecmo’s Japanese Dreamcast Limited Edition manual (JP DC) gives metric
profiles. The US PS2 Hardcore character-select screenshot also shows Kasumi
at 158 cm. The US Dreamcast manual gives [Kasumi][kas-us] and [Ayane][aya-us]
as 5′2″, rounded to inches. The shared skeleton is compatible with those
different published figures. For Tengu, [Japan’s official conversion table][shaku]
gives 10 sun per shaku and 0.30303 m per shaku. That puts 7 shaku
1 sun at about 215.2 cm. Bayman’s later profile is for comparison only.

| Pack | Picker | This game | Other game | Pose | Source checked |
| --- | --- | ---: | ---: | ---: | --- |
| `doa2` | KASUMI | 158 | — | 96.9 | [JP DC PDF 19][doa219] and [Hardcore PDF 8][hardcore8] |
| `doa2` | AYANE | 157 | — | 94.0 | [JP DC PDF 29][doa229] |
| `doa2` | ZACK | 180 | — | 127.3 | [JP DC PDF 25][doa225] |
| `doa2` | TINA | 174 | — | 118.8 | [JP DC PDF 23][doa223] |
| `doa2` | JANN LEE | 173 | — | 132.5 | [JP DC PDF 27][doa227] |
| `doa2` | EIN | 180 | — | 122.7 | [JP DC PDF 30][doa230] |
| `doa2` | RYU HAYABUSA | 177 | — | 106.1 | [JP DC PDF 20][doa220] |
| `doa2` | GEN FU | 170 | — | 111.3 | [JP DC PDF 21][doa221] |
| `doa2` | HELENA | 170 | — | 116.2 | [JP DC PDF 22][doa222] |
| `doa2` | LEON | 192 | — | 111.1 | [JP DC PDF 26][doa226] |
| `doa2` | BASS | 196 | — | 125.9 | [JP DC PDF 24][doa224] |
| `doa2` | LEI FANG | 163 | — | 103.4 | [JP DC PDF 28][doa228] |
| `doa2` | TENGU | 215.2 | — | 110.7 | [Hardcore PDF 42][hardcore42] (7 shaku 1 sun) |
| `doa2` | BAYMAN | — | 188 | 111.1 | [DOA6 Bayman][bayman] |

## Tekken 3

The US PlayStation manual profiles the ten starters. The additional
profiles come from Namco Hometek and Prima’s *Tekken 3 Official Strategy
Guide* (1998). Forest Law is the character in this game. Kuma and Eddy’s
figures do not establish heights for Panda and Tiger.

| Pack | Picker | This game | Other game | Pose | Source checked |
| --- | --- | ---: | ---: | ---: | --- |
| `t3` | Paul | 187 | — | 127.6–127.7 | [T3 PDF 25][t325] |
| `t3` | Law | 177 | — | 116.0 | [T3 PDF 24][t324] (Forest) |
| `t3` | Lei | 175 | — | 118.3–118.4 | [T3 PDF 26][t326] |
| `t3` | King | 200 | — | 134.6 | [T3 PDF 27][t327] |
| `t3` | Yoshimitsu | 178 | — | 129.5–129.6 | [T3 PDF 29][t329] |
| `t3` | Nina | 161 | — | 125.3–129.8 | [T3 PDF 28][t328] |
| `t3` | Hwoarang | 181 | — | 125.7–125.9 | [T3 PDF 22][t322] |
| `t3` | Xiaoyu | 157 | — | 109.4–109.6 | [T3 PDF 21][t321] |
| `t3` | Eddy | 188 | — | 114.5 | [T3 PDF 23][t323] |
| `t3` | Jin | 180 | — | 129.6 | [T3 PDF 20][t320] |
| `t3` | Julia | 165 | — | 110.6–112.8 | [T3 Prima PDF 128][prima128] |
| `t3` | Kuma | 280 | — | 150.4 | [T3 Prima PDF 114][prima114] (Kuma only) |
| `t3` | Bryan | 186 | — | 129.9–130.1 | [T3 Prima PDF 106][prima106] |
| `t3` | Heihachi | 179 | — | 123.2–123.3 | [T3 Prima PDF 120][prima120] |
| `t3` | Ogre | — | — | 139.1 | [T3 PDF 20][t320] onwards, no profile |
| `t3` | Mokujin | 178 | — | 129.5 | [T3 Prima PDF 136][prima136] |
| `t3` | Gun Jack | 220 | — | 128.1–128.2 | [T3 Prima PDF 98][prima98] |
| `t3` | Gon | — | — | 53.0 | [T3 PDF 20][t320] onwards, no profile |
| `t3` | Anna | 163 | — | 129.8–130.1 | [T3 Prima PDF 144][prima144] |
| `t3` | Doctor B. | — | — | 105.9–109.5 | [T3 PDF 20][t320] onwards, no profile |
| `t3` | True Ogre | — | — | 132.6 | [T3 PDF 20][t320] onwards, no profile |

## Tekken Tag Tournament

Namco’s US PS2 manual identifies its twenty starting fighters. Each
combined entry covers all its costumes in the pose column. A named profile
belongs only to that member of the pair. In particular, the Eddy and
Mokujin figures do not apply to Tiger and Tetsujin. No figure was verified
for Roger, Alex, Devil or Angel.

The *Tekken 2* references marked Gamest come from *Gamest Mook* 15,
published by Shinseisha with [Namco credited for production support][credit].
Those pages document earlier versions of the fighters.

| Pack | Picker | This game | Other game | Pose | Source checked |
| --- | --- | ---: | ---: | ---: | --- |
| `ttt` | Paul | 187 | — | 130.9 | [TTT PDF 15][ttt15] |
| `ttt` | Law | 177 | — | 123.1 | [TTT PDF 16][ttt16] (Forest) |
| `ttt` | Lei | 175 | — | 120.8 | [TTT PDF 16][ttt16] |
| `ttt` | King | 200 | — | 136.3 | [TTT PDF 17][ttt17] |
| `ttt` | Yoshimitsu | 178 | — | 133.0 | [TTT PDF 18][ttt18] |
| `ttt` | Nina | 161 | — | 125.2 | [TTT PDF 17][ttt17] |
| `ttt` | Hwoarang | 181 | — | 129.4 | [TTT PDF 19][ttt19] |
| `ttt` | Xiaoyu | 157 | — | 109.7 | [TTT PDF 18][ttt18] |
| `ttt` | Eddy / Tiger | 188 | — | 118.6 | [TTT PDF 19][ttt19] (Eddy only) |
| `ttt` | Jin | 180 | — | 132.8 | [TTT PDF 15][ttt15] |
| `ttt` | Julia | 165 | — | 114.9 | [TTT PDF 20][ttt20] |
| `ttt` | Kuma / Panda | — | 280 | 150.2 | [T3 Prima PDF 114][prima114] (Kuma only) |
| `ttt` | Bryan | 186 | — | 133.2 | [TTT PDF 24][ttt24] |
| `ttt` | Heihachi | 179 | — | 125.2 | [TTT PDF 24][ttt24] |
| `ttt` | Ogre | — | — | 141.3 | [TTT PDF 14][ttt14] limits profiles to starters |
| `ttt` | Mokujin / Tetsujin | — | 178 | 132.8–135.3 | [T3 Prima PDF 136][prima136] |
| `ttt` | Gun Jack | 220 | — | 131.9–134.6 | [TTT PDF 20][ttt20] |
| `ttt` | Roger / Alex | — | — | 118.0 | [TTT PDF 14][ttt14] limits profiles to starters |
| `ttt` | Anna | 163 | — | 128.7–129.9 | [TTT PDF 22][ttt22] |
| `ttt` | Kazuya | — | 181 | 132.9 | [Tekken PDF 14][t114] |
| `ttt` | True Ogre | — | — | 130.3 | [TTT PDF 14][ttt14] limits profiles to starters |
| `ttt` | Jack-2 | — | 235 | 133.0 | [T2 PDF 22][t222] |
| `ttt` | P.Jack | — | 235 | 146.2 | [T2 Gamest PDF 19][gamest19] |
| `ttt` | Michelle | 163 | — | 118.1 | [TTT PDF 22][ttt22] |
| `ttt` | Wang | — | 165 | 117.6 | [T2 Gamest PDF 9][gamest9] |
| `ttt` | Lee | — | 178 | 134.5 | [T2 Gamest PDF 5][gamest5] |
| `ttt` | Armor King | 193 | — | 143.5 | [TTT PDF 23][ttt23] |
| `ttt` | Ganryu | 189 | — | 121.2 | [TTT PDF 23][ttt23] |
| `ttt` | Kunimitsu | — | 173 | 123.3 | [T2 Gamest PDF 21][gamest21] |
| `ttt` | Devil / Angel | — | — | 124.3–138.4 | [TTT PDF 14][ttt14] limits profiles to starters |
| `ttt` | Jun | 170 | — | 122.1 | [TTT PDF 21][ttt21] |
| `ttt` | Bruce | — | 190 | 137.8 | [T2 Gamest PDF 11][gamest11] |
| `ttt` | Baek | 180 | — | 136.5 | [TTT PDF 21][ttt21] |
| `ttt` | Unknown | — | — | 121.4 | [TTT PDF 14][ttt14] limits profiles to starters |

## Tekken 4

The [US PS2 manual][t4] and [Namco arcade biographies][t4arc] omit
heights. Earlier profiles below are for the same identity. Marshall and
Forest Law have separate sources. Violet is Lee Chaolan. Christie’s slot
can also show Eddy, whose [Tag profile][ttt19] gives 188 cm. This does not
supply a height for Christie. Kuma’s figure does not apply to Panda.

| Pack | Picker | This game | Other game | Pose | Source checked |
| --- | --- | ---: | ---: | ---: | --- |
| `t4` | Paul Phoenix | — | 187 | 134.1 | [TTT PDF 15][ttt15] |
| `t4` | Marshall Law | — | 179 | 121.2 | [T2 PDF 20][t220] |
| `t4` | Lei Wulong | — | 175 | 121.8–122.2 | [TTT PDF 16][ttt16] |
| `t4` | King | — | 200 | 137.0 | [TTT PDF 17][ttt17] |
| `t4` | Yoshimitsu | — | 178 | 132.6 | [TTT PDF 18][ttt18] |
| `t4` | Nina Williams | — | 161 | 132.8 | [TTT PDF 17][ttt17] |
| `t4` | Hwoarang | — | 181 | 128.3 | [TTT PDF 19][ttt19] |
| `t4` | Ling Xiaoyu | — | 157 | 109.3 | [TTT PDF 18][ttt18] |
| `t4` | Christie Monteiro | — | — | 120.3–124.7 | [T4 Christie Monteiro][t4-christie] |
| `t4` | Jin Kazama | — | 180 | 130.8 | [TTT PDF 15][ttt15] |
| `t4` | Julia Chang | — | 165 | 114.9 | [TTT PDF 20][ttt20] |
| `t4` | Kuma | — | 280 | 140.5 | [T3 Prima PDF 114][prima114] (Kuma only) |
| `t4` | Bryan Fury | — | 186 | 132.6 | [TTT PDF 24][ttt24] |
| `t4` | Heihachi Mishima | — | 179 | 123.9 | [TTT PDF 24][ttt24] |
| `t4` | Kazuya Mishima | — | 181 | 130.7 | [Tekken PDF 14][t114] |
| `t4` | Violet | — | 178 | 132.3 | [T2 Gamest PDF 5][gamest5] ([Lee][t4-violet]) |
| `t4` | Steve Fox | — | — | 139.3 | [T4 Steve Fox][t4-steve] |
| `t4` | Craig Marduk | — | — | 167.1 | [T4 Craig Marduk][t4-craig] |
| `t4` | Combot | — | — | 133.4 | [T4 Combot][t4-combot] |

## Recheck a change

1. Verify the profile and form. Add the relevant source even when it omits
   height. Record conflicting editions separately and retain the original units.
2. Run the full picker check with all ten converted packs and a GPU.
   It prints both profile columns next to each measured range and reports a
   missing row or a change over 1 mm at either endpoint. An asset-free test
   checks the table structure, source references and coverage of all games.
3. Investigate any change against the original standing rig and native poses
   before updating the measured range. Compare both human and Beast forms
   when they share a conversion. Do not use a profile as a runtime multiplier.

```sh
cargo test --locked --release -p openkumite --lib height_sources_cover_every_title
export OPENKUMITE_ASSETS=/path/to/converted/assets
cargo test --locked --release -p openkumite --lib crossover_roster_stature -- --ignored --nocapture
cargo test --locked --release -p kumite_game --lib ps1_standing_hips -- --ignored
```

[aya-us]: https://archive.org/download/Dead_or_Alive_2_2000_Tecmo_US/Dead_or_Alive_2_2000_Tecmo_US.pdf#page=16
[bayman]: https://teamninja-studio.com/doa6/uk/chara_bayman.html
[br114]: https://www.videogamemanual.com/ps1/Bloody%20Roar%20%28USA%29.pdf#page=14
[br120]: https://www.videogamemanual.com/ps1/Bloody%20Roar%20%28USA%29.pdf#page=20
[br126]: https://www.videogamemanual.com/ps1/Bloody%20Roar%20%28USA%29.pdf#page=26
[br128]: https://www.videogamemanual.com/ps1/Bloody%20Roar%20%28USA%29.pdf#page=28
[br2]: https://db.hfsplay.fr/files/2019/08/02/Bloody_Roar_II_USA_GWiNTBP.pdf#page=11
[br3-alice]: https://web.archive.org/web/20010608064907/http://www.bloody-roar.com/chara/chara_alice.html
[br3-baku]: https://web.archive.org/web/20010608065811/http://www.bloody-roar.com/chara/chara_baku.html
[br3-busu]: https://web.archive.org/web/20010608065957/http://www.bloody-roar.com/chara/chara_busu.html
[br3-gado]: https://web.archive.org/web/20010608071131/http://www.bloody-roar.com/chara/chara_gado.html
[br3-jenny]: https://web.archive.org/web/20010608071952/http://www.bloody-roar.com/chara/chara_jenny.html
[br3-kohryu]: https://web.archive.org/web/20010418224022/http://www.bloody-roar.com/chara/chara_kohryu.html
[br3-long]: https://web.archive.org/web/20010418223828/http://www.bloody-roar.com/chara/chara_long.html
[br3-marvel]: https://web.archive.org/web/20010826082338/http://www.bloody-roar.com/chara/chara_marvel.html
[br3-shen]: https://web.archive.org/web/20010608074726/http://www.bloody-roar.com/chara/chara_shen.html
[br3-stun]: https://web.archive.org/web/20010608075621/http://www.bloody-roar.com/chara/chara_stun.html
[br3-uranus]: https://web.archive.org/web/20010418224818/http://www.bloody-roar.com/chara/chara_uranus.html
[br3-uriko]: https://web.archive.org/web/20010608081217/http://www.bloody-roar.com/chara/chara_uriko.html
[br3-xion]: https://web.archive.org/web/20010608082008/http://www.bloody-roar.com/chara/chara_xion.html
[br3-yugo]: https://web.archive.org/web/20010608083215/http://www.bloody-roar.com/chara/chara_yugo.html
[doa219]: https://db.hfsplay.fr/files/2020/01/09/Dead_or_Alive_2_Limited_Edition_Jap_jKaVij0.pdf#page=19
[doa220]: https://db.hfsplay.fr/files/2020/01/09/Dead_or_Alive_2_Limited_Edition_Jap_jKaVij0.pdf#page=20
[doa221]: https://db.hfsplay.fr/files/2020/01/09/Dead_or_Alive_2_Limited_Edition_Jap_jKaVij0.pdf#page=21
[doa222]: https://db.hfsplay.fr/files/2020/01/09/Dead_or_Alive_2_Limited_Edition_Jap_jKaVij0.pdf#page=22
[doa223]: https://db.hfsplay.fr/files/2020/01/09/Dead_or_Alive_2_Limited_Edition_Jap_jKaVij0.pdf#page=23
[doa224]: https://db.hfsplay.fr/files/2020/01/09/Dead_or_Alive_2_Limited_Edition_Jap_jKaVij0.pdf#page=24
[doa225]: https://db.hfsplay.fr/files/2020/01/09/Dead_or_Alive_2_Limited_Edition_Jap_jKaVij0.pdf#page=25
[doa226]: https://db.hfsplay.fr/files/2020/01/09/Dead_or_Alive_2_Limited_Edition_Jap_jKaVij0.pdf#page=26
[doa227]: https://db.hfsplay.fr/files/2020/01/09/Dead_or_Alive_2_Limited_Edition_Jap_jKaVij0.pdf#page=27
[doa228]: https://db.hfsplay.fr/files/2020/01/09/Dead_or_Alive_2_Limited_Edition_Jap_jKaVij0.pdf#page=28
[doa229]: https://db.hfsplay.fr/files/2020/01/09/Dead_or_Alive_2_Limited_Edition_Jap_jKaVij0.pdf#page=29
[doa230]: https://db.hfsplay.fr/files/2020/01/09/Dead_or_Alive_2_Limited_Edition_Jap_jKaVij0.pdf#page=30
[eighting]: https://www.8ing.co.jp/museum/prd/br2/
[fox]: https://www.8ing.co.jp/museum/prd/blood/fox.html
[greg]: https://www.8ing.co.jp/museum/prd/blood/greg.html
[hardcore42]: https://www.videogamemanual.com/PS2/DOA2-%20Hardcore%20%28USA%29.pdf#page=42
[hardcore8]: https://www.videogamemanual.com/PS2/DOA2-%20Hardcore%20%28USA%29.pdf#page=8
[hudson]: https://web.archive.org/web/20010604002336/http://www.bloody-roar.com/chara/chara.html
[kas-us]: https://archive.org/download/Dead_or_Alive_2_2000_Tecmo_US/Dead_or_Alive_2_2000_Tecmo_US.pdf#page=11
[mitsuko]: https://www.8ing.co.jp/museum/prd/blood/mitsuko.html
[prima106]: https://archive.org/download/tekken-3-prima-strategy-guide/Tekken%203%20Prima%20Strategy%20Guide_text.pdf#page=106
[prima114]: https://archive.org/download/tekken-3-prima-strategy-guide/Tekken%203%20Prima%20Strategy%20Guide_text.pdf#page=114
[prima120]: https://archive.org/download/tekken-3-prima-strategy-guide/Tekken%203%20Prima%20Strategy%20Guide_text.pdf#page=120
[prima128]: https://archive.org/download/tekken-3-prima-strategy-guide/Tekken%203%20Prima%20Strategy%20Guide_text.pdf#page=128
[prima136]: https://archive.org/download/tekken-3-prima-strategy-guide/Tekken%203%20Prima%20Strategy%20Guide_text.pdf#page=136
[prima144]: https://archive.org/download/tekken-3-prima-strategy-guide/Tekken%203%20Prima%20Strategy%20Guide_text.pdf#page=144
[prima98]: https://archive.org/download/tekken-3-prima-strategy-guide/Tekken%203%20Prima%20Strategy%20Guide_text.pdf#page=98
[shaku]: https://www.maff.go.jp/e/data/stat/95th/attach/pdf/index-39.pdf#page=2
[t114]: https://www.videogamemanual.com/ps1/Tekken%20%28USA%29.pdf#page=14
[t220]: https://www.videogamemanual.com/ps1/Tekken%202%20%28USA%29.pdf#page=20
[t222]: https://www.videogamemanual.com/ps1/Tekken%202%20%28USA%29.pdf#page=22
[t320]: https://www.videogamemanual.com/ps1/Tekken%203%20%28USA%29.pdf#page=20
[t321]: https://www.videogamemanual.com/ps1/Tekken%203%20%28USA%29.pdf#page=21
[t322]: https://www.videogamemanual.com/ps1/Tekken%203%20%28USA%29.pdf#page=22
[t323]: https://www.videogamemanual.com/ps1/Tekken%203%20%28USA%29.pdf#page=23
[t324]: https://www.videogamemanual.com/ps1/Tekken%203%20%28USA%29.pdf#page=24
[t325]: https://www.videogamemanual.com/ps1/Tekken%203%20%28USA%29.pdf#page=25
[t326]: https://www.videogamemanual.com/ps1/Tekken%203%20%28USA%29.pdf#page=26
[t327]: https://www.videogamemanual.com/ps1/Tekken%203%20%28USA%29.pdf#page=27
[t328]: https://www.videogamemanual.com/ps1/Tekken%203%20%28USA%29.pdf#page=28
[t329]: https://www.videogamemanual.com/ps1/Tekken%203%20%28USA%29.pdf#page=29
[t4]: https://www.videogamemanual.com/PS2/Tekken%204%20%28USA%29.pdf
[t4-christie]: https://bandainamco-am.co.jp/am/vg/tekken4/special/characters/christie.php
[t4-combot]: https://bandainamco-am.co.jp/am/vg/tekken4/special/characters/combot.php
[t4-craig]: https://bandainamco-am.co.jp/am/vg/tekken4/special/characters/craig.php
[t4-steve]: https://bandainamco-am.co.jp/am/vg/tekken4/special/characters/steve.php
[t4-violet]: https://bandainamco-am.co.jp/am/vg/tekken4/special/characters/violet.php
[t4arc]: https://bandainamco-am.co.jp/am/vg/tekken4/special/characters/
[ttt14]: https://db.hfsplay.fr/files/2019/09/03/Tekken_Tag_Tournament_BDjFYry.pdf#page=14
[ttt15]: https://db.hfsplay.fr/files/2019/09/03/Tekken_Tag_Tournament_BDjFYry.pdf#page=15
[ttt16]: https://db.hfsplay.fr/files/2019/09/03/Tekken_Tag_Tournament_BDjFYry.pdf#page=16
[ttt17]: https://db.hfsplay.fr/files/2019/09/03/Tekken_Tag_Tournament_BDjFYry.pdf#page=17
[ttt18]: https://db.hfsplay.fr/files/2019/09/03/Tekken_Tag_Tournament_BDjFYry.pdf#page=18
[ttt19]: https://db.hfsplay.fr/files/2019/09/03/Tekken_Tag_Tournament_BDjFYry.pdf#page=19
[ttt20]: https://db.hfsplay.fr/files/2019/09/03/Tekken_Tag_Tournament_BDjFYry.pdf#page=20
[ttt21]: https://db.hfsplay.fr/files/2019/09/03/Tekken_Tag_Tournament_BDjFYry.pdf#page=21
[ttt22]: https://db.hfsplay.fr/files/2019/09/03/Tekken_Tag_Tournament_BDjFYry.pdf#page=22
[ttt23]: https://db.hfsplay.fr/files/2019/09/03/Tekken_Tag_Tournament_BDjFYry.pdf#page=23
[ttt24]: https://db.hfsplay.fr/files/2019/09/03/Tekken_Tag_Tournament_BDjFYry.pdf#page=24
[vf413]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=13
[vf414]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=14
[vf415]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=15
[vf416]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=16
[vf417]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=17
[vf418]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=18
[vf419]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=19
[vf420]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=20
[vf421]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=21
[vf422]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=22
[vf423]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=23
[vf424]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=24
[vf425]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=25
[vf426]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=26
[vf427]: https://db.hfsplay.fr/files/2019/09/02/Virtua_Fighter_4_-_Evolution_WpvqV87.pdf#page=27
[gamest19]: https://archive.org/download/Tekken-2-Gamest-Mook/Tekken%202%20%5BAct.1%5D%20Gamest%20Mook.pdf#page=19
[gamest21]: https://archive.org/download/Tekken-2-Gamest-Mook/Tekken%202%20%5BAct.1%5D%20Gamest%20Mook.pdf#page=21
[gamest11]: https://archive.org/download/Tekken-2-Gamest-Mook/Tekken%202%20%5BAct.1%5D%20Gamest%20Mook.pdf#page=11
[gamest9]: https://archive.org/download/Tekken-2-Gamest-Mook/Tekken%202%20%5BAct.1%5D%20Gamest%20Mook.pdf#page=9
[gamest5]: https://archive.org/download/Tekken-2-Gamest-Mook/Tekken%202%20%5BAct.1%5D%20Gamest%20Mook.pdf#page=5
[credit]: https://archive.org/download/Tekken-2-Gamest-Mook/Tekken%202%20%5BAct.1%5D%20Gamest%20Mook.pdf#page=140
