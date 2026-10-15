/** Root of the click-through "frame" window: paints the border around the
 * screen below the bar, with rounded inner corners (frame.rs reserves it). */
function Frame() {
	return (
		<div className="frame">
			<div className="frame-hole" />
		</div>
	);
}

export default Frame;
