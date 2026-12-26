/** A page that cannot be drawn must not take the rail or "stop everything" with it. */
import { Component, type ReactNode } from "react";

type Props = {
  onStop: () => void;
  /** Changes when the user picks a page, the same one included: a broken one is drawn again. */
  visit?: number;
  /** The side panel is not the page's `main`. */
  isPanel?: boolean;
  children: ReactNode;
};

export class PageBoundary extends Component<Props, { isBroken: boolean }> {
  state = { isBroken: false };
  static getDerivedStateFromError = () => ({ isBroken: true });

  componentDidUpdate(before: Props) {
    if (this.state.isBroken && before.visit !== this.props.visit) this.retry();
  }

  retry = () => this.setState({ isBroken: false });

  render() {
    if (!this.state.isBroken) return this.props.children;
    const Frame = this.props.isPanel ? "aside" : "main";
    return (
      <Frame className={this.props.isPanel ? "hins ag-ov" : "body"} tabIndex={-1}>
        <div className="col">
          <div className="note warm" role="alert">
            {this.props.isPanel ? "แผงนี้" : "หน้านี้"}แสดงผลไม่ได้ — กด “ลองใหม่” หรือปิดแล้วเปิดแอปใหม่{" "}
            <button type="button" className="btn sm" onClick={this.retry}>
              ลองใหม่
            </button>{" "}
            <button type="button" className="btn sm" onClick={this.props.onStop}>
              หยุดทุกงาน
            </button>
          </div>
        </div>
      </Frame>
    );
  }
}
