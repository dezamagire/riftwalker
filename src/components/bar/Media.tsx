import { mediaAction, type MediaState } from "../../lib/ipc.ts";
import { useMediaPosition } from "../../lib/useWidgets.ts";
import Icon from "../Icon.tsx";
import { popoverButton } from "../../lib/popover.ts";

export function MediaControls({ media, big = false }: { media: MediaState; big?: boolean }) {
	const size = big ? 16 : 11;
	return (
		<>
			<button
				className="b"
				aria-label="Previous track"
				disabled={!media.canPrevious}
				onClick={() => mediaAction("previous")}
			>
				<Icon name="prev" filled size={size} />
			</button>
			<button
				className="b"
				aria-label={media.playing ? "Pause" : "Play"}
				onClick={() => mediaAction("toggle")}
			>
				<Icon name={media.playing ? "pause" : "play"} filled size={size} />
			</button>
			<button
				className="b"
				aria-label="Next track"
				disabled={!media.canNext}
				onClick={() => mediaAction("next")}
			>
				<Icon name="next" filled size={size} />
			</button>
		</>
	);
}

/** Now playing from Windows' media session (any player using system media controls). */
function Media({ media }: { media: MediaState }) {
	const position = useMediaPosition(media);

	if (!media.available) return null;

	const progress = media.duration > 0 ? (position / media.duration) * 100 : 0;

	return (
		<span className={`g sg`}>
			<button
				className="b now"
				data-popover="song"
				title={[media.title, media.artist].filter(Boolean).join(" — ")}
				onClick={popoverButton("song")}
			>
				{media.thumbnail ? (
					<img className="art" src={media.thumbnail} alt="" />
				) : (
					<span className="badge art">
						<Icon name="note" size={11} />
					</span>
				)}
				<span className="now-text">
					<span className="now-title">{media.title || media.app}</span>
					{media.artist && <span className="now-artist">{media.artist}</span>}
				</span>
			</button>
			<MediaControls media={media} />
			{progress > 0 && (
				<span className="ln">
					<i style={{ width: `%` }} />
				</span>
			)}
		</span>
	);
}

export default Media;
