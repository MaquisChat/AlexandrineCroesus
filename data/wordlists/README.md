# Word lists

## `eff_large_wordlist.txt`

The word list the app draws a generated passphrase from: six words, each
chosen at random from these 7,776 (`crates/core/src/vault/passphrase.rs`,
which embeds the file unchanged).

- **What it is:** "EFF's Long Wordlist", 7,776 lines, each a five-digit dice
  number (digits 1 to 6), one tab and one word.
- **Publisher:** the Electronic Frontier Foundation, July 2016. Its page
  <https://www.eff.org/dice> links the file and the article that explains
  how the list was made ("EFF's New Wordlists for Random Passphrases",
  Joseph Bonneau, 19 July 2016,
  <https://www.eff.org/deeplinks/2016/07/new-wordlists-random-passphrases>).
- **Source:** <https://www.eff.org/files/2016/07/18/eff_large_wordlist.txt>.
- **Received:** 2026-12-16, downloaded from that address on the build
  machine, where `www.eff.org` was allowed for this download. It was not
  supplied by hand.
- **Size:** 108,800 bytes.
- **SHA-256:** `addd35536511597a02fa0a9ff1e5284677b8883b83e986e43f15a3db996b903e`
- **Checked on receipt** (task 1.1b, step 0): the size and hash above, which
  the plan had pinned beforehand; 7,776 lines, each five digits from 1 to 6,
  one tab and one word; the digit groups run from `11111` to `66666` in
  rising order with none missing; line feeds only.

The file is kept exactly as it was received: never re-typed, re-saved or
re-wrapped. The test `word_list_file_is_unchanged` checks its size and hash
on every test run, so a changed byte fails the build.

## Licence

Word list by the Electronic Frontier Foundation, licensed CC BY 4.0
(Creative Commons Attribution 4.0 International).

Where that is stated, as read on 2026-12-16: neither the dice page nor the
article states a licence for the list itself, and the file carries none.
Both pages link, at their foot, "Copyright (CC BY)" to the EFF's copyright
policy, <https://www.eff.org/copyright>, which says:

> Any and all original material on the EFF website may be freely distributed
> at will under the Creative Commons Attribution 4.0 International License
> (CC-BY), unless otherwise noted. All material that is not original to EFF
> may require permission from the copyright holder to redistribute.

and

> If you redistribute something you got from the EFF site, it is appreciated
> if you make it known where the file originated, so people can get more
> info or updated versions.

The dice page calls the file "EFF's Long Wordlist", and neither page notes
another licence for it. The Creative Commons badge beside the first sentence
links to CC BY 3.0 US (<http://creativecommons.org/licenses/by/3.0/us/>);
the sentence itself names 4.0 International, and this note follows the
sentence.
