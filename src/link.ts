/**
 * How the keyboard is attached and what that allows. The 2.4 GHz receiver
 * carries global lighting, the sleep timer and the clock; per-key RGB and
 * the screen need the cable (the vendor software can't do them wirelessly
 * either).
 */
export type Link = "cable" | "receiver";

export const CABLE_ONLY = "Disponible solo con cable USB";

/** What to tell the user when the receiver doesn't echo a command. */
export const SLEEPY_HINT =
  "El teclado puede estar dormido: pulse una tecla e inténtelo de nuevo.";

export function linkLabel(link: Link | null | undefined): string {
  switch (link) {
    case "cable":
      return "Cable USB";
    case "receiver":
      return "2.4G (receptor)";
    default:
      return "Sin conexión";
  }
}

/**
 * Make sure a receiver error carries the wake-up hint. The backend's
 * no-ack message already ends with it; anything else that mentions the
 * receiver not answering gets it appended.
 */
export function withSleepyHint(message: string): string {
  if (message.includes(SLEEPY_HINT)) return message;
  const noAnswer = /receptor|receiver/i.test(message) && /confirm|acknowledg|respond|contest/i.test(message);
  return noAnswer ? `${message} ${SLEEPY_HINT}` : message;
}
