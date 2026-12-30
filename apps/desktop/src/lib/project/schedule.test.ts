import { describe, expect, it } from "vitest";
import type { StartView, WhenView } from "../api/generated/commands.ts";
import { kindOf, minutesWith, minuteText, USUAL, whenOf, withKind } from "./schedule.ts";

const monthly: WhenView = { days: { type: "month", day: 15 }, hour: 6, minute: 30 };

describe("the sentence of a schedule", () => {
  it("names the kind of each start", () => {
    expect(kindOf(null)).toBe("off");
    expect(kindOf({ type: "newFile" })).toBe("newFile");
    expect(kindOf({ type: "moment", when: USUAL })).toBe("week");
    expect(kindOf({ type: "moment", when: monthly })).toBe("month");
  });

  it("starts with the usual moment when the project has none", () => {
    expect(whenOf(null)).toEqual(USUAL);
    expect(whenOf({ type: "newFile" })).toEqual(USUAL);
    expect(whenOf({ type: "moment", when: monthly })).toEqual(monthly);
  });

  it("keeps the hour when the kind changes, and the day when the kind stays", () => {
    const daily: StartView = { type: "moment", when: { days: { type: "every" }, hour: 6, minute: 30 } };
    expect(withKind("every", monthly)).toEqual(daily);
    expect(withKind("month", monthly)).toEqual({ type: "moment", when: monthly });
    expect(withKind("week", monthly)).toEqual({ type: "moment", when: { ...monthly, days: USUAL.days } });
    expect(withKind("newFile", monthly)).toEqual({ type: "newFile" });
  });

  it("keeps a minute that is not in the list", () => {
    expect(minutesWith(15)).toHaveLength(12);
    expect(minutesWith(7).slice(0, 4)).toEqual([0, 5, 7, 10]);
    expect(minuteText(5)).toBe("05");
  });
});
