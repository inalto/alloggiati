import { getPlace, type Place, type PlaceCode } from "./api";
import { formatDate } from "./format";

const known = new Map<PlaceCode, Promise<Place | null>>();

/** Le tabelle non cambiano ad app aperta: ogni luogo si chiede una volta sola. */
export function placeByCode(code: PlaceCode): Promise<Place | null> {
  let place = known.get(code);
  if (!place) {
    place = getPlace(code);
    place.catch(() => known.delete(code));
    known.set(code, place);
  }
  return place;
}

export function rememberPlace(place: Place) {
  known.set(place.code, Promise.resolve(place));
}

export const placeLabel = (place: Place) =>
  place.kind === "comune" ? `${place.name} (${place.province})` : place.name;

export const placeNote = (place: Place) => {
  const ended = place.endValidity
    ? `${place.kind === "comune" ? "Comune cessato" : "Stato cessato"} il ${formatDate(place.endValidity)}`
    : "";
  return ended || (place.kind === "state" ? "Stato" : "Comune");
};
