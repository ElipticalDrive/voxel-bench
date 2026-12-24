### Colour

- Colour leaves the renderer in one form (owner, 2026-12-07): linear signed fixed point, 1.0
  being the full white of SDR. Values below zero are colours outside the primaries, kept for
  the mapping to a display of wider gamut (owner, 2026-12-08). A renderer solving for more
  accuracy than is asked of it is slowed down, and a fixed point lets free choices at compile
  time (smaller numbers) take the rest. The form is stated by the colour type, so the core
  still knows no colour: **◇** as the form its values are written in (see [Edge
  types](edge-types.md)), so every colour written is in it and no component makes it so itself. A precedent is scRGB's 16-bit form (linear and signed, 1.0 at 8192:
  13 bits after the point, up to about 7.5).
  - The view carries three knobs for it: the white point (a default of 203 cd/m², BT.2408's
    reference white, and the user's offset from it); the headroom above white, in whole bits (none:
    SDR; h bits: up to 2^h times white); the precision, in bits after the point. The precision is a
    request, met or exceeded, never missed: a component is free to use smaller numbers wherever they
    still meet it, chosen at compile time, so it costs nothing while running.
  - The precision is 8 bits after the point unless the user chose otherwise, a floor a carrier
    may exceed (working data holds more); the final rounding to a display's codes is the mapping
    to the display's, not the form's (owner, 2026-12-10).
  - The headroom and the precision are knobs of the view needing recompilation (owner,
    2026-12-08; what that means: [Features](features.md)).
  - **◇** The headroom has a largest value, 4 bits (16 times white), the highest code is
    compiled for: a view stating more is refused, naming the knob, when its structure is compiled,
    not clipped to it in silence.
  - Light becomes the form inside the structure, as part of the shading and lighting (owner,
    2026-12-08): the form is the working data wherever it is pertinent, and the common form of
    the colour the structure gives out.
  - There is one structure in a renderer, agnostic to what its outputs go to (owner, 2026-12-08).
    The mapping to a display is done by the program (the editor) after the structure: it applies
    the display's curve, clips to the headroom the display states and rounds to its codes, SDR
    or HDR (owner, 2026-12-08).
  - The mapping to a display only converts to the display's codes and does no tone mapping: a
    tone curve is a post effect, working in the common form of the colour (owner, 2026-12-09).
    The resampling to the view's size stands before it (owner, 2026-12-09).
  - That the precision is met is a check, not a hope: a component's declared rounding loss
    (the largest difference it was seen at, in steps of floating point, per device) is held
    against the requested precision by measuring the scored output's difference in the
    form's own steps (2^-precision) at the top of the headroom range: at most half a step
    (owner, 2026-12-08).
