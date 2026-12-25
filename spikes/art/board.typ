// typst compile --root . --font-path apps/game/assets/fonts spikes/art/board.typ target/art/board.pdf
// The pictures come from scene.py. Page sizes are in television pixels at 1920 × 1080.

#let players = (
  (rgb("#fddd04"), "Maya"), (rgb("#d45eb5"), "Théo"), (rgb("#c3b0fc"), "Lina"), (rgb("#f8f8f8"), "Oscar"),
  (rgb("#fe9f61"), "Noor"), (rgb("#5885f8"), "Félix"), (rgb("#42c7b1"), "Zoé"), (rgb("#a3866c"), "Ivan"),
  (rgb("#6cfe9e"), "Jade"), (rgb("#ff451f"), "Sam"),
)
#let on-colour = rgb("#211f33")

#let directions = (
  (
    id: "workshop", name: "1 · Workshop",
    line: "Real toys under a low evening sun. Worn paint, felt road, oiled wood, glazed tiles.",
    light: (bg: rgb("#e6d8bd"), surface: rgb("#fbf4e4"), ink: rgb("#2c211b"), accent: rgb("#b2442c"), on: white),
    dark: (bg: rgb("#211915"), surface: rgb("#352922"), ink: rgb("#f4e8d2"), accent: rgb("#f0a552"), on: rgb("#211915")),
  ),
  (
    id: "night", name: "2 · Night",
    line: "The same toys after bedtime. String lights mark the road, headlights and lamps do the rest.",
    light: (bg: rgb("#d5d8ea"), surface: rgb("#f7f7fd"), ink: rgb("#1d2040"), accent: rgb("#4a4fa8"), on: white),
    dark: (bg: rgb("#101225"), surface: rgb("#1f2342"), ink: rgb("#f5ead1"), accent: rgb("#ffb450"), on: rgb("#101225")),
  ),
  (
    id: "flat", name: "3 · Flat",
    line: "Plain saturated colours, no texture, almost no shading. Shape and contrast carry everything.",
    light: (bg: rgb("#ffffff"), surface: rgb("#eceeff"), ink: rgb("#1b1c4b"), accent: rgb("#d92546"), on: white),
    dark: (bg: rgb("#1b1c4b"), surface: rgb("#2c2e70"), ink: rgb("#ffffff"), accent: rgb("#ffc06b"), on: rgb("#1b1c4b")),
  ),
)

#let picture(id, shot, ..size) = image("/target/art/" + id + "_" + shot + ".png", fit: "cover", ..size)
#let number(i, size) = box(
  fill: players.at(i).at(0), radius: size, inset: (x: size * 0.42), height: size * 1.25,
  align(horizon, text(size, on-colour, weight: 600)[#(i + 1)]),
)
#let ordinal(n) = str(n) + if n == 1 { "st" } else if n == 2 { "nd" } else if n == 3 { "rd" } else { "th" }

// Points of tracks/house.toml, seen from above.
#let road = toml("/tracks/house.toml").points.map(p => (p.at.at(0), p.at.at(2)))
#let along(t) = {
  let n = road.len()
  let i = calc.floor(t)
  let u = t - i
  let p(k) = road.at(calc.rem(i + k + n, n))
  let axis(k) = {
    let (a, b, c, d) = (p(-1).at(k), p(0).at(k), p(1).at(k), p(2).at(k))
    0.5 * (2 * b + (c - a) * u + (2 * a - 5 * b + 4 * c - d) * u * u + (3 * b - a - 3 * c + d) * u * u * u)
  }
  (axis(0), axis(1))
}
#let map(width, ink) = {
  let scale = width / 190
  let place-at(t) = { let (x, z) = along(t); ((x + 10) * scale, (z + 140) * scale) }
  let steps = range(road.len() * 10).map(i => place-at(i / 10))
  box(width: width, height: 250 * scale, {
    place(curve(
      stroke: (paint: ink, thickness: 13pt, join: "round"),
      curve.move(steps.first()), ..steps.slice(1).map(p => curve.line(p)), curve.close(),
    ))
    for i in range(10).rev() {
      let (x, y) = place-at(5.6 - i * 0.42)
      place(dx: x - 13pt, dy: y - 13pt, circle(
        radius: 13pt, fill: players.at(i).at(0), stroke: 2pt + on-colour,
        inset: 0pt, align(center + horizon, text(15pt, on-colour, weight: 600)[#(i + 1)]),
      ))
    }
  })
}

#let view(d, i) = box(width: 480pt, height: 360pt, clip: true, {
  picture(d.id, "v" + str(i + 1), width: 100%, height: 100%)
  let shaded(body) = box(fill: on-colour.transparentize(25%), radius: 20pt, inset: (x: 11pt, y: 5pt), body)
  place(top + left, dx: 12pt, dy: 12pt, shaded({
    number(i, 20pt)
    h(8pt)
    text(22pt, white, weight: 600, ordinal(i + 1))
  }))
  place(top + right, dx: -12pt, dy: 12pt, shaded(text(18pt, white, weight: 500)[Lap 2/3]))
})

#let race(d) = {
  let t = d.dark
  let centre = block(width: 960pt, height: 360pt, fill: t.bg, inset: 24pt, grid(
    columns: (270pt, 1fr), column-gutter: 36pt, align: horizon,
    map(236pt, t.ink.transparentize(35%)),
    grid(columns: (1fr, 1fr), column-gutter: 28pt, row-gutter: 17pt, ..range(5).map(row => (row, row + 5)).flatten().map(i => {
      set text(25pt, t.ink, weight: 500)
      grid(columns: (38pt, 62pt, 1fr, auto), align: horizon + left,
        [#(i + 1)], number(i, 20pt), players.at(i).at(1),
        text(18pt, t.ink.transparentize(25%), if i == 0 { "Lap 2" } else { "+" + str(calc.quo(i * 87, 100)) + "." + str(calc.rem(calc.quo(i * 87, 10), 10)) }))
    })),
  ))
  grid(columns: 4, view(d, 0), view(d, 1), view(d, 2), view(d, 3),
    view(d, 4), grid.cell(colspan: 2, centre), view(d, 5),
    view(d, 6), view(d, 7), view(d, 8), view(d, 9))
}

#let lobby(d, t) = box(width: 960pt, height: 540pt, fill: t.bg, clip: true, inset: 32pt, {
  set text(17pt, t.ink, weight: 500)
  grid(columns: (1fr, auto), align: horizon, text(38pt, weight: 700)[Choose your kart],
    [Room #h(6pt) #text(25pt, weight: 700, tracking: 2pt)[K7PM 4XQD]])
  v(16pt)
  grid(columns: (1fr, 330pt), column-gutter: 22pt, align: top,
    grid(columns: (1fr, 1fr), gutter: 12pt, ..range(6).map(i => block(
      width: 100%, height: 104pt, fill: t.surface, radius: 16pt, inset: 14pt, {
        grid(columns: (auto, 1fr, auto), column-gutter: 12pt, align: horizon,
          number(i, 22pt), text(23pt, weight: 600, players.at(i).at(1)),
          if i < 4 { box(fill: t.accent, radius: 12pt, inset: (x: 10pt, y: 6pt), text(15pt, t.on, weight: 600)[Ready]) })
        v(1fr)
        text(16pt, t.ink.transparentize(20%), ("Sprinter · Phone", "Heavy · Gamepad", "Drifter · Phone", "All-rounder · Phone",
          "Choosing · Gamepad", "Choosing · Keyboard").at(i))
      })), grid.cell(colspan: 2, block(width: 100%, height: 48pt, radius: 16pt, stroke: 2pt + t.ink.transparentize(65%),
        align(center + horizon)[Press drift, or scan the code, to join]))),
    block(width: 100%, fill: t.surface, radius: 16pt, clip: true, {
      picture(d.id, "turn", width: 100%, height: 186pt)
      block(above: 0pt, inset: 16pt, width: 100%, {
        stack(spacing: 12pt, text(23pt, weight: 600)[Kitchen counter], [3 laps · 10 karts · 4 bots])
        v(18pt)
        block(width: 100%, height: 56pt, fill: t.accent, radius: 16pt, align(center + horizon, text(23pt, t.on, weight: 600)[Start the race]))
        v(2pt)
      })
    }))
})

#set text(font: "Fredoka", fallback: false)
#set page(width: 1920pt, height: 1080pt, margin: 0pt)
#set par(spacing: 0pt)

#for d in directions {
  page(fill: d.dark.bg, {
    grid(columns: (1152pt, 768pt),
      picture(d.id, "hero", width: 1152pt, height: 820pt),
      picture(d.id, "turn", width: 768pt, height: 820pt))
    block(inset: (x: 56pt, y: 44pt), {
      text(84pt, d.dark.ink, weight: 700, d.name)
      v(26pt)
      text(32pt, d.dark.ink, d.line)
    })
  })
  page(race(d))
  page(height: 540pt, grid(columns: 2, lobby(d, d.light), lobby(d, d.dark)))
}

#let night = directions.at(0).dark
#page(height: 680pt, fill: night.bg, margin: 64pt, {
  set text(24pt, night.ink)
  text(64pt, weight: 700)[Materials, their noise and their sound]
  v(40pt)
  block(width: 100%, picture("workshop", "swatches", width: 100%))
  v(28pt)
  grid(columns: (1fr,) * 8, column-gutter: 22pt,
    ..(
      ("Wood", "Stretched fBm, bent by a second noise", "Worktop, jumps: a dry, hollow knock"),
      ("Felt", "Fine fBm over Gabor fibres", "Road: a soft, even rustle"),
      ("Paint", "Brushed fBm, worn where edges meet a threshold", "Karts touching: thock, no ring"),
      ("Ceramic", "Slow warped fBm, Voronoi cracks", "Rare, muted tick"),
      ("Card", "fBm stretched along the flutes", "Boxes: a low, short pop"),
      ("Sugar", "Voronoi F1 grains", "Kerbs: a quiet crunch"),
      ("Brass", "fBm stretched along the brushing", "Wind-up key: soft ratchet"),
      ("Rubber", "Two layers of fBm, blotches and grain", "Drift: a low rub, never a screech"),
    ).map(((name, noise, sound)) => {
      text(32pt, weight: 700, name)
      v(16pt)
      text(21pt, noise)
      v(18pt)
      text(21pt, night.accent, sound)
    }))
})

// Machado, Oliveira and Fernandes, 2009, for a complete deficiency.
#let sights = (
  ("Full colour vision", ((1, 0, 0), (0, 1, 0), (0, 0, 1))),
  ("Protanopia", ((0.152286, 1.052583, -0.204868), (0.114503, 0.786281, 0.099216), (-0.003882, -0.048116, 1.051998))),
  ("Deuteranopia", ((0.367322, 0.860646, -0.227968), (0.280085, 0.672501, 0.047413), (-0.01182, 0.04294, 0.968881))),
  ("Tritanopia", ((1.255528, -0.076749, -0.178779), (-0.078411, 0.930809, 0.147602), (0.004733, 0.691367, 0.3039))),
)
#let seen(colour, matrix) = {
  let parts = color.linear-rgb(colour).components(alpha: false).map(c => c / 100%)
  color.linear-rgb(..matrix.map(row => calc.clamp(row.zip(parts).map(((a, b)) => a * b).sum(), 0, 1) * 100%))
}
#let before = ("#ffb81a", "#1ab39e", "#ed5c99", "#80c733", "#8c66d9", "#ff8033", "#59b8f2", "#ede8d9", "#996640", "#8c99ad").map(rgb)
#page(height: 760pt, fill: night.bg, margin: 64pt, {
  set text(26pt, night.ink, weight: 500)
  let row(colours, matrix) = grid(columns: (1fr,) * 10, column-gutter: 8pt, ..colours.enumerate().map(((i, c)) => block(
    width: 100%, height: 84pt, radius: 14pt, fill: seen(c, matrix), align(center + horizon, text(34pt, on-colour, weight: 700)[#(i + 1)]))))
  text(64pt, weight: 700)[Kart colours, as each player sees them]
  v(40pt)
  grid(columns: (250pt, 1fr, 1fr), column-gutter: 40pt, row-gutter: 26pt, align: horizon,
    [], [Before], [Now],
    ..sights.map(((name, matrix)) => (name, row(before, matrix), row(players.map(p => p.at(0)), matrix))).flatten())
})
