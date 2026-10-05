// Obviously fake values that still match the key shapes. Built at runtime so no key-shaped literal
// sits in the repo (the TC-NFR-006 scan would flag it).
export const OPENAI_KEY = ["sk", "FAKE", "TESTKEY", "1234567890"].join("-");
export const OPENROUTER_KEY = ["sk", "or", "v1", "FAKEFAKEFAKE0000abcd"].join("-");
export const ANTHROPIC_KEY = ["sk", "ant", "FAKEFAKE", "AbCdEfGhIjKlMnOp9876"].join("-");
export const XAI_KEY = "xai" + "-FAKEFAKEFAKEFAKE" + "0000000000wxyz";
export const GOOGLE_KEY = "AIza" + "FAKEFAKEFAKEFAKEFAKEFAKEFAKEFAKE123";
export const BEARER_TOKEN = "eyJhbGciOi" + ".payload12345." + "sig67890ab";
export const ODD_SHAPE_SECRET = "hunter2-not-a-known-shape-4321";
