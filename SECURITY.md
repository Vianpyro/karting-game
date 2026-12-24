# Security policy

The game has a server on the Internet and runs on the PCs and phones of its players.

Report a vulnerability through [GitHub's private vulnerability reporting](https://github.com/Vianpyro/karting-game/security/advisories/new), never in a public issue. Say what an attacker can do, from where, and how to reproduce it, with the version or the commit. You will get an answer within a week. There is no bug bounty.

Of most interest, in this order:

1. Running code on the server or on a player's PC with a network message, a track file or a phone.
2. Entering a room without its code, or taking another player's seat.
3. Stopping a race or the server with little traffic.
4. Deciding a race from a modified game, beyond sending inputs a player could send.
5. A released program that this repository's workflows did not build.

Flooding by volume is out of scope.
