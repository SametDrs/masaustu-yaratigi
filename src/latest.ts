/** A question that may be asked again before it is answered: an answer older than one already used is
 *  dropped. Rejects if `ask` does. */
export function latest<T>(ask: () => Promise<T>, use: (answer: T) => void): () => Promise<void> {
  let asked = 0;
  let used = 0;
  return async () => {
    const ticket = ++asked;
    const answer = await ask();
    if (ticket < used) return;
    used = ticket;
    use(answer);
  };
}
