import { useEffect } from "react";
import { windowStartDragging } from "./window";

/**
 * 这些地方按下不算「拖窗口」：
 * - 可交互控件：按钮、链接、表单、可编辑区
 * - `dialog`：弹窗里全是可点可选的文字，背景板按下不该动窗口
 * - `.item`：列表整行是「点一行开编辑」，按下再轻微移动就变拖窗口会很别扭
 * - `[data-no-drag]` / `[draggable]`：留给以后显式标注和原生拖拽
 */
const NO_DRAG =
  'button, a, input, select, textarea, label, summary, dialog, ' +
  '[contenteditable="true"], [draggable="true"], [data-no-drag], .item';

/** 位移超过这个距离才算拖动：否则一次点击会被当成拖拽起点，点击被系统拖动循环吃掉 */
const THRESHOLD = 4;

/**
 * 窗口任意空白处都能拖。
 *
 * 监听挂在 window 上，不是挂在 `.app` 上：`.app` 有 10px 圆角，圆角外那几个像素落在
 * body 上，挂容器里正好漏掉最边上一圈——那圈恰恰是最像「窗口边框」、最想拖的地方。
 *
 * 拖动一旦开始就不再监听 mouseup：`startDragging()` 之后系统的拖动循环接手，
 * 页面收不到抬起的那个事件，留着监听会攒成一层层的空订阅。
 */
export function useWindowDrag() {
  useEffect(() => {
    let origin: { x: number; y: number } | null = null;

    const release = () => {
      origin = null;
      window.removeEventListener("mousemove", onMove);
      window.removeEventListener("mouseup", release);
      window.removeEventListener("blur", release);
    };

    const onMove = (event: MouseEvent) => {
      if (!origin) return;
      if (Math.abs(event.screenX - origin.x) + Math.abs(event.screenY - origin.y) < THRESHOLD) return;
      release();
      void windowStartDragging();
    };

    const onDown = (event: MouseEvent) => {
      if (event.button !== 0 || event.defaultPrevented) return;
      const target = event.target as HTMLElement | null;
      if (!target || target.closest(NO_DRAG)) return;
      // 标了 user-select:text 的地方（输入框、状态栏路径）留着选字，别被拖走
      if (getComputedStyle(target).userSelect === "text") return;
      origin = { x: event.screenX, y: event.screenY };
      window.addEventListener("mousemove", onMove);
      window.addEventListener("mouseup", release);
      window.addEventListener("blur", release);
    };

    window.addEventListener("mousedown", onDown);
    return () => {
      release();
      window.removeEventListener("mousedown", onDown);
    };
  }, []);
}
