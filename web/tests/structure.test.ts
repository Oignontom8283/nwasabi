// The HTML structure (tags, classes, attributes, texts) of the components: a recorded reference keeps the interface identical
// during refactors. This is not a pixel comparison: the CSS is not touched by these tests.
import { mount } from "@vue/test-utils";
import { reactive } from "vue";
import { describe, expect, it } from "vitest";
import { KeyMap } from "@nwasabi/js";
import { i18n } from "../src/i18n.js";
import CalculatorSvg from "../src/components/CalculatorSvg.vue";

function fakeEmulator() {
  const state = reactive({ keymapVersion: 0, loaded: false, running: false, needsData: false, appName: "" });
  return { state, keymap: () => KeyMap.default(), press: () => {}, attach: () => {} };
}

const global = () => ({ plugins: [i18n], provide: { emulator: fakeEmulator() }, stubs: { ScreenView: true } });

describe("components structure", () => {
  it("the calculator (play mode)", () => {
    expect(mount(CalculatorSvg, { global: global() }).html()).toMatchSnapshot();
  });
  it("the calculator (mapping view)", () => {
    expect(mount(CalculatorSvg, { props: { mode: "map" }, global: global() }).html()).toMatchSnapshot();
  });
});
