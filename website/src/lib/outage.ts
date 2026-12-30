/** A made-up website on the street that is down. `done` counts what happened already. */
export interface Outage {
  site: string;
  done: number;
}

export const CHECKS = 3;

interface Tell {
  checked: (site: string, times: number) => void;
  down: (site: string) => void;
  up: (site: string) => void;
}

/** What happens next: three failed checks, the email, and then the website is up again. */
export function goOn(outage: Outage, tell: Tell): void {
  outage.done += 1;

  if (outage.done <= CHECKS) {
    tell.checked(outage.site, outage.done);
  } else if (outage.done === CHECKS + 1) {
    tell.down(outage.site);
  } else {
    tell.up(outage.site);
  }
}

/** The milliseconds until then, when no Patch has to walk there. The email stays longer, so that there is time to read it. */
export const pauseOf = ({ done }: Outage): number => (done > CHECKS ? 4000 : 1000);
