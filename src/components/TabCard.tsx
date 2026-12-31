export function TabCard({ title, sub, picture, style }: { title: string; sub: string; picture?: string; style?: React.CSSProperties }) {
  return (
    <div className="tab-card" role="tooltip" style={style}>
      <b>{title}</b>
      <span>{sub}</span>
      {picture && <img src={picture} alt="" />}
    </div>
  );
}
