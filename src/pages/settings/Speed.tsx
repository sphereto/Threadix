import { Row } from "../../components/Controls";
import { median, useTimings } from "../../lib/timing";

/** How long the main steps took in this session, so slow ones can be found and fixed. */
export function Speed() {
  const samples = useTimings((s) => s.samples);
  const names = Object.keys(samples).sort();
  return (
    <Row title="Speed" hint="How long steps took since you started, in milliseconds. No addresses are kept. Quote these when something feels slow">
      {names.length === 0 ? (
        <span>Nothing measured yet</span>
      ) : (
        <table className="speed">
          <thead>
            <tr><th>Step</th><th>Last</th><th>Typical</th><th>Worst</th><th>Times</th></tr>
          </thead>
          <tbody>
            {names.map((n) => {
              const list = samples[n];
              return (
                <tr key={n}>
                  <td>{n}</td><td>{list[list.length - 1]}</td><td>{Math.round(median(list))}</td><td>{Math.max(...list)}</td><td>{list.length}</td>
                </tr>
              );
            })}
          </tbody>
        </table>
      )}
    </Row>
  );
}
