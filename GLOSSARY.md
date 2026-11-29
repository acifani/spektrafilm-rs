# spektrafilm

The language of a spectral film simulator and the photo editor built on it.

## Language

### Photos and film

**RAW file**:
A file of sensor data saved by a camera, before demosaicing.
_Avoid_: raw (on its own), raw image

**Decoded input**:
The linear image that enters the film engine after a photo file is decoded.
_Avoid_: raw, source image

**Film exposure**:
The light recorded by each film layer, before development.
_Avoid_: raw

**Film profile**:
The measured properties of one film stock or print paper.
_Avoid_: profile (on its own), preset

**Color profile**:
A description embedded in an image file that says what its color values mean.
_Avoid_: profile (on its own)

**Film format**:
The physical size of the simulated film frame. Together with the image dimensions, it sets the scale of grain and halation.
_Avoid_: sensor size, crop

**X-Trans**:
The 6x6 color filter pattern used by Fujifilm sensors such as the one in the X-T5.
_Avoid_: Fuji Bayer

### Rendering

**Film engine**:
The simulation that turns decoded input and edit settings into a finished image, through film, print, and scan. It does not include photo decoding.
_Avoid_: pipeline (for the whole product), filter

**Native f64 reference**:
The film engine output that every other engine result is compared with.
_Avoid_: golden image, ground truth

**Preview**:
The image shown while a person edits.
_Avoid_: thumbnail, render (on its own)

**Export**:
The full-resolution image file that a person saves.
_Avoid_: preview save

**100% view**:
A view in which detail appears at export scale.
_Avoid_: zoom, full-size preview

**Repeatable effect**:
An effect that gives the same result each time for the same input and settings, such as halation.
_Avoid_: deterministic FX

**Random effect**:
An effect that uses random numbers, such as grain or glare.
_Avoid_: noise (for grain or glare)

**Step**:
One level out of 255 in an 8-bit color channel.
_Avoid_: unit, count

### Project

**MVP**:
The first version of the browser editor offered for release.
_Avoid_: prototype, beta

**Owner**:
The person who approves this repository's product decisions, color changes, and releases.
_Avoid_: user (for the owner), maintainer

**Spike**:
A throwaway test that answers a question and never ships.
_Avoid_: first version
