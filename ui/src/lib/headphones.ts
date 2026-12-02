// Headphone product art per colour, extracted from the official Smart Control
// Plus assets (Flutter `products/m4/<colour>_hero.webp`). The device reports
// its colour inside the model id, e.g. "M4AEBT Teal".
import black from "@/assets/headphones/black.webp";
import brown from "@/assets/headphones/brown.webp";
import copper from "@/assets/headphones/copper.webp";
import denim from "@/assets/headphones/denim.webp";
import graphite from "@/assets/headphones/graphite.webp";
import pride from "@/assets/headphones/pride.webp";
import se80y from "@/assets/headphones/se80y.webp";
import teal from "@/assets/headphones/teal.webp";
import white from "@/assets/headphones/white.webp";
import yotd from "@/assets/headphones/yotd.webp";

/** Colour tokens shipped by the official app. */
export const HEADPHONE_COLOURS = [
  "black",
  "white",
  "graphite",
  "copper",
  "denim",
  "brown",
  "teal",
  "pride",
  "se80y",
  "yotd",
] as const;

export type HeadphoneColour = (typeof HEADPHONE_COLOURS)[number];

const ART: Record<HeadphoneColour, string> = {
  black,
  white,
  graphite,
  copper,
  denim,
  brown,
  teal,
  pride,
  se80y,
  yotd,
};

// Swatch used for the small accent badge in the header.
const SWATCH: Record<HeadphoneColour, string> = {
  black: "#2b2b2e",
  white: "#ececec",
  graphite: "#4a4a4f",
  copper: "#b06a3c",
  denim: "#3f5f7a",
  brown: "#5b4a42",
  teal: "#3f8f92",
  pride: "#c04b8a",
  se80y: "#c9a24a",
  yotd: "#7a3f4a",
};

/**
 * Resolve the reported model id to a colour token.
 *
 * The device model looks like "M4AEBT Teal" (or just "M4AEBT" for the
 * default black/dark finish). Unknown models fall back to black.
 */
export function resolveColour(modelId: string | null | undefined): HeadphoneColour {
  if (!modelId) return "black";
  const lower = modelId.toLowerCase();
  // "se80y" is the 80th-anniversary edition; match it before "yotd".
  for (const colour of HEADPHONE_COLOURS) {
    if (lower.includes(colour)) return colour;
  }
  // Variants Sennheiser ships but the model string may not spell out.
  if (lower.includes("sand")) return "brown";
  return "black";
}

export function headphoneArt(colour: HeadphoneColour): string {
  return ART[colour];
}

export function colourSwatch(colour: HeadphoneColour): string {
  return SWATCH[colour];
}

/** Human label ("Teal" → "Teal"). */
export function colourLabel(colour: HeadphoneColour): string {
  if (colour === "se80y") return "80Y";
  if (colour === "yotd") return "YOTD";
  return colour.charAt(0).toUpperCase() + colour.slice(1);
}
