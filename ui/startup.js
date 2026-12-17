// Loads a module that can fail to load right at start-up, trying again a few times.
// `load(attempt)` gives the module or throws; attempt 0 is the first try. Returns the module, or
// null when every try failed. `wait` is how long to pause after a failed try, in ms.
export async function loadWithRetry(load, { tries = 6, wait = (n) => 250 * (n + 1) } = {}) {
  for (let attempt = 0; attempt < tries; attempt += 1) {
    try {
      return await load(attempt);
    } catch (error) {
      console.error('the interface did not load, trying again', attempt, error);
      await new Promise((resolve) => setTimeout(resolve, wait(attempt)));
    }
  }
  return null;
}
